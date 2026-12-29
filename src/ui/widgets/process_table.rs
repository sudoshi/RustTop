use iced::font::{Font, Weight};
use iced::widget::{
    button, column, container, row, scrollable, text, text_input, Column, Row, Space,
};
use iced::{Background, Border, Color, Element, Length, Padding, Theme};

use crate::config::ProcessColumnVisibility;
use crate::metrics::memory::MemoryMetrics;
use crate::metrics::process::{ProcessInfo, ProcessMetrics, SortField};
use crate::theme::colors::{lerp_color, with_alpha};
use crate::theme::glass::{
    glass_button_style, glass_elevated_style, glass_input_style, glass_scrollable_style,
    INNER_RADIUS,
};
use crate::theme::GlassPalette;
use crate::ui::app::Message;

const FILTER_INPUT_ID: &str = "process_filter";
pub const PROCESS_TABLE_SCROLL_ID: &str = "process_table";
pub const PROCESS_ROW_HEIGHT: f32 = 28.0;
const PROCESS_OVERSCAN_ROWS: usize = 8;
const INITIAL_PROCESS_WINDOW_ROWS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq)]
struct ProcessWindow {
    start: usize,
    end: usize,
    top_spacer_height: f32,
    bottom_spacer_height: f32,
}

pub struct ProcessTableViewOptions<'a> {
    pub selected: Option<usize>,
    pub pending_kill_pid: Option<u32>,
    pub pending_signal_label: &'static str,
    pub saved_filters: &'a [String],
    pub columns: &'a ProcessColumnVisibility,
    pub scroll_y: f32,
    pub viewport_height: f32,
    pub show_details: bool,
    pub palette: GlassPalette,
}

fn header_button<'a>(
    label: &str,
    field: SortField,
    current: &SortField,
    ascending: bool,
    palette: GlassPalette,
) -> Element<'a, Message> {
    let active = *current == field;
    let arrow = if active {
        if ascending {
            " ▲"
        } else {
            " ▼"
        }
    } else {
        ""
    };

    button(
        text(format!("{label}{arrow}"))
            .size(11)
            .font(Font {
                weight: if active {
                    Weight::Semibold
                } else {
                    Weight::Medium
                },
                ..Font::DEFAULT
            })
            .color(if active {
                lerp_color(palette.accent_cyan, Color::WHITE, 0.16)
            } else {
                palette.text_secondary
            }),
    )
    .on_press(Message::SortBy(field))
    .padding(Padding::from([2, 4]))
    .style(move |_theme: &Theme, status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: if hovered {
                Some(Background::Color(with_alpha(palette.glass_specular, 0.10)))
            } else {
                None
            },
            text_color: if active {
                palette.accent_cyan
            } else if hovered {
                palette.text_primary
            } else {
                palette.text_secondary
            },
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .into()
}

/// Frameless Process table body hosted inside the unified right-panel `glass_panel_frame`.
pub fn process_table_body<'a>(
    processes: &'a ProcessMetrics,
    options: ProcessTableViewOptions<'a>,
) -> Element<'a, Message> {
    let palette = options.palette;

    let filter_input = text_input("Filter processes... (/ to focus)", &processes.filter)
        .id(text_input::Id::new(FILTER_INPUT_ID))
        .on_input(Message::FilterChanged)
        .size(12)
        .padding(Padding::from([6, 12]))
        .style(move |_theme, status| glass_input_style(palette, status))
        .width(Length::Fill);

    let filter_bar = row![
        filter_input,
        button(text("Tree").size(10.5))
            .on_press(Message::ToggleTreeMode)
            .padding(Padding::from([5, 9]))
            .style(move |_theme: &Theme, status| {
                glass_button_style(palette, processes.tree_mode, palette.accent_blue, status)
            }),
        button(text("Details").size(10.5))
            .on_press(Message::ToggleProcessDetails)
            .padding(Padding::from([5, 9]))
            .style(move |_theme: &Theme, status| {
                glass_button_style(palette, options.show_details, palette.accent_cyan, status)
            }),
    ]
    .spacing(5)
    .align_y(iced::Alignment::Center);

    let saved_filter_row = saved_filter_bar(options.saved_filters, &processes.filter, palette);

    let mut headers = Row::new().spacing(4).padding(Padding::from([5, 8]));

    if options.columns.pid {
        headers = headers.push(
            container(header_button(
                "PID",
                SortField::Pid,
                &processes.sort_field,
                processes.sort_ascending,
                palette,
            ))
            .width(Length::Fixed(58.0)),
        );
    }

    headers = headers.push(
        container(header_button(
            "Name",
            SortField::Name,
            &processes.sort_field,
            processes.sort_ascending,
            palette,
        ))
        .width(Length::Fill),
    );

    if options.columns.cpu {
        headers = headers.push(
            container(header_button(
                "CPU%",
                SortField::Cpu,
                &processes.sort_field,
                processes.sort_ascending,
                palette,
            ))
            .width(Length::Fixed(56.0)),
        );
    }

    if options.columns.memory {
        headers = headers.push(
            container(header_button(
                "Memory",
                SortField::Memory,
                &processes.sort_field,
                processes.sort_ascending,
                palette,
            ))
            .width(Length::Fixed(92.0)),
        );
    }

    if options.columns.status {
        headers = headers.push(
            container(header_button(
                "Status",
                SortField::Status,
                &processes.sort_field,
                processes.sort_ascending,
                palette,
            ))
            .width(Length::Fixed(72.0)),
        );
    }

    let headers = headers
        .push(Space::with_width(Length::Shrink))
        .align_y(iced::Alignment::Center);

    let header_container = container(headers)
        .style(move |_theme: &Theme| container::Style {
            background: Some(
                with_alpha(palette.glass_elevated, palette.surface_alpha(0.38)).into(),
            ),
            border: Border {
                color: with_alpha(palette.glass_specular, 0.14),
                width: 1.0,
                radius: INNER_RADIUS.into(),
            },
            ..Default::default()
        })
        .width(Length::Fill);

    let filtered = processes.filtered_processes();
    let window = process_window(filtered.len(), options.scroll_y, options.viewport_height);

    let mut proc_rows: Vec<Element<'a, Message>> =
        Vec::with_capacity(window.end.saturating_sub(window.start) + 2);

    if window.top_spacer_height > 0.0 {
        proc_rows.push(Space::with_height(Length::Fixed(window.top_spacer_height)).into());
    }

    for (window_idx, proc_info) in filtered[window.start..window.end].iter().enumerate() {
        let idx = window.start + window_idx;
        let is_selected = options.selected == Some(idx);
        let is_filter_match =
            !processes.filter.is_empty() && process_matches_filter(proc_info, &processes.filter);

        let name_color = if field_contains_filter(&proc_info.name, &processes.filter) {
            palette.accent_yellow
        } else if is_selected {
            lerp_color(palette.accent_cyan, Color::WHITE, 0.25)
        } else {
            palette.text_primary
        };

        let cpu_color = palette.heat_color(proc_info.cpu_usage.min(100.0));

        let process_name = if proc_info.user.is_empty() {
            proc_info.name.clone()
        } else {
            format!("{} [{}]", proc_info.name, proc_info.user)
        };
        let memory_text = format!(
            "{} / {}",
            MemoryMetrics::format_bytes(proc_info.memory),
            MemoryMetrics::format_bytes(proc_info.virtual_memory),
        );
        let status_text = format!(
            "{} {}",
            proc_info.status,
            format_runtime(proc_info.run_time),
        );

        let mut row_content = Row::new()
            .spacing(4)
            .padding(Padding::from([3, 8]))
            .align_y(iced::Alignment::Center);

        if options.columns.pid {
            row_content = row_content.push(
                container(text(format!("{}", proc_info.pid)).size(11).color(
                    if !processes.filter.is_empty()
                        && proc_info.pid.to_string().contains(&processes.filter)
                    {
                        palette.accent_yellow
                    } else {
                        palette.text_dim
                    },
                ))
                .width(Length::Fixed(58.0)),
            );
        }

        row_content = row_content.push(
            container(
                row![
                    Space::with_width(Length::Fixed((proc_info.depth * 14) as f32)),
                    text(process_name)
                        .size(11.5)
                        .font(Font {
                            weight: if is_selected {
                                Weight::Semibold
                            } else {
                                Weight::Normal
                            },
                            ..Font::DEFAULT
                        })
                        .color(name_color),
                ]
                .spacing(2)
                .align_y(iced::Alignment::Center),
            )
            .width(Length::Fill),
        );

        if options.columns.cpu {
            row_content = row_content.push(
                container(
                    text(format!("{:.1}", proc_info.cpu_usage))
                        .size(11)
                        .font(Font {
                            weight: if proc_info.cpu_usage >= 25.0 {
                                Weight::Semibold
                            } else {
                                Weight::Normal
                            },
                            ..Font::DEFAULT
                        })
                        .color(cpu_color),
                )
                .width(Length::Fixed(56.0)),
            );
        }

        if options.columns.memory {
            row_content = row_content.push(
                container(text(memory_text).size(10.5).color(lerp_color(
                    palette.mem_color,
                    Color::WHITE,
                    0.14,
                )))
                .width(Length::Fixed(92.0)),
            );
        }

        if options.columns.status {
            row_content = row_content.push(
                container(text(status_text).size(10.5).color(palette.text_secondary))
                    .width(Length::Fixed(72.0)),
            );
        }

        let is_even = idx.is_multiple_of(2);
        let proc_row = button(row_content)
            .on_press(Message::SelectProcess(idx))
            .padding(0)
            .height(Length::Fixed(PROCESS_ROW_HEIGHT))
            .width(Length::Fill)
            .style(move |_theme: &Theme, status| {
                let hovered = matches!(status, button::Status::Hovered);
                // Pure flat translucent row highlights (zero gradients)
                let background = if is_selected {
                    Some(Background::Color(with_alpha(palette.accent_cyan, 0.20)))
                } else if hovered {
                    Some(Background::Color(with_alpha(palette.glass_specular, 0.08)))
                } else if is_filter_match {
                    Some(Background::Color(with_alpha(palette.accent_yellow, 0.12)))
                } else if is_even {
                    None
                } else {
                    Some(Background::Color(with_alpha(palette.glass_specular, 0.032)))
                };

                let border = if is_selected {
                    Border {
                        color: with_alpha(palette.accent_cyan, 0.65),
                        width: 1.0,
                        radius: 8.0.into(),
                    }
                } else if hovered {
                    Border {
                        color: with_alpha(palette.glass_specular, 0.14),
                        width: 1.0,
                        radius: 8.0.into(),
                    }
                } else {
                    Border {
                        radius: 8.0.into(),
                        ..Default::default()
                    }
                };

                button::Style {
                    background,
                    text_color: palette.text_primary,
                    border,
                    ..Default::default()
                }
            });

        proc_rows.push(proc_row.into());
    }

    if window.bottom_spacer_height > 0.0 {
        proc_rows.push(Space::with_height(Length::Fixed(window.bottom_spacer_height)).into());
    }

    let process_list = scrollable(column(proc_rows).spacing(0))
        .id(iced::widget::scrollable::Id::new(PROCESS_TABLE_SCROLL_ID))
        .on_scroll(|viewport| Message::ProcessTableScrolled {
            offset_y: viewport.absolute_offset().y,
            viewport_height: viewport.bounds().height,
        })
        .style(move |_theme, status| glass_scrollable_style(palette, status))
        .height(Length::Fill);

    let mut content = Column::new().spacing(6).push(filter_bar);

    if let Some(saved_filter_row) = saved_filter_row {
        content = content.push(saved_filter_row);
    }

    if let Some(pid) = options.pending_kill_pid {
        content = content.push(
            container(
                text(format!(
                    "Press k or Delete again to send {} to PID {pid}",
                    options.pending_signal_label
                ))
                .size(11)
                .font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                })
                .color(lerp_color(palette.accent_red, Color::WHITE, 0.2)),
            )
            .padding(Padding::from([5, 10]))
            .style(move |_theme: &Theme| {
                glass_elevated_style(palette, Some(palette.accent_red), INNER_RADIUS)
            })
            .width(Length::Fill),
        );
    }

    if options.show_details {
        if let Some(selected_process) = options.selected.and_then(|idx| filtered.get(idx)).copied()
        {
            content = content.push(process_detail_view(
                selected_process,
                &processes.filter,
                palette,
            ));
        }
    }

    content
        .push(header_container)
        .push(process_list)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn process_detail_view<'a>(
    process: &'a ProcessInfo,
    filter: &str,
    palette: GlassPalette,
) -> Element<'a, Message> {
    let parent = process
        .parent_pid
        .map(|pid| pid.to_string())
        .unwrap_or_else(|| "-".to_string());
    let threads = process
        .thread_count
        .map(|count| count.to_string())
        .unwrap_or_else(|| "-".to_string());
    let exe = process.exe.as_deref().unwrap_or("-");
    let cwd = process.cwd.as_deref().unwrap_or("-");
    let command = if process.cmd.is_empty() {
        "-"
    } else {
        process.cmd.as_str()
    };

    container(
        column![
            row![
                text(format!("PID {}", process.pid))
                    .size(11)
                    .font(Font {
                        weight: Weight::Semibold,
                        ..Font::DEFAULT
                    })
                    .color(palette.accent_cyan),
                text(format!("PPID {parent}"))
                    .size(11)
                    .color(palette.text_secondary),
                text(format!("Threads {threads}"))
                    .size(11)
                    .color(palette.text_secondary),
                text(format!("Started {}", process.start_time))
                    .size(11)
                    .color(palette.text_secondary),
            ]
            .spacing(12),
            text(format!("Exe: {exe}"))
                .size(10)
                .color(palette.text_secondary),
            text(format!("Cwd: {cwd}"))
                .size(10)
                .color(palette.text_secondary),
            text(format!("Cmd: {command}")).size(10).color(
                if field_contains_filter(command, filter) {
                    palette.accent_yellow
                } else {
                    palette.text_dim
                }
            ),
        ]
        .spacing(3),
    )
    .padding(Padding::from([7, 10]))
    .style(move |_theme: &Theme| {
        glass_elevated_style(palette, Some(palette.accent_cyan), INNER_RADIUS)
    })
    .width(Length::Fill)
    .into()
}

fn saved_filter_bar<'a>(
    saved_filters: &'a [String],
    current_filter: &str,
    palette: GlassPalette,
) -> Option<Element<'a, Message>> {
    if saved_filters.is_empty() {
        return None;
    }

    let mut filters = Row::new().spacing(5).align_y(iced::Alignment::Center);
    for filter in saved_filters.iter().take(6) {
        let is_active = filter == current_filter;
        let label = truncate_filter_label(filter);
        filters = filters.push(
            button(text(label).size(10).font(Font {
                weight: if is_active {
                    Weight::Semibold
                } else {
                    Weight::Normal
                },
                ..Font::DEFAULT
            }))
            .on_press(Message::ApplySavedFilter(filter.clone()))
            .padding(Padding::from([2, 8]))
            .style(move |_theme: &Theme, status| {
                glass_button_style(palette, is_active, palette.accent_cyan, status)
            }),
        );
    }

    Some(filters.into())
}

fn truncate_filter_label(filter: &str) -> String {
    const MAX_CHARS: usize = 18;
    let mut chars = filter.chars();
    let label: String = chars.by_ref().take(MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{label}...")
    } else {
        label
    }
}

fn format_runtime(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let seconds = seconds % 60;

    if hours > 0 {
        format!("{hours}h{minutes:02}m")
    } else if minutes > 0 {
        format!("{minutes}m{seconds:02}s")
    } else {
        format!("{seconds}s")
    }
}

fn process_matches_filter(process: &ProcessInfo, filter: &str) -> bool {
    field_contains_filter(&process.name, filter)
        || process.pid.to_string().contains(filter)
        || field_contains_filter(&process.cmd, filter)
}

fn field_contains_filter(value: &str, filter: &str) -> bool {
    if filter.is_empty() {
        return false;
    }

    value.to_lowercase().contains(&filter.to_lowercase())
}

fn process_window(total_rows: usize, scroll_y: f32, viewport_height: f32) -> ProcessWindow {
    let viewport_rows = if viewport_height > 0.0 {
        (viewport_height / PROCESS_ROW_HEIGHT).ceil() as usize
    } else {
        INITIAL_PROCESS_WINDOW_ROWS
    };
    let first_visible = (scroll_y.max(0.0) / PROCESS_ROW_HEIGHT).floor() as usize;
    let start = first_visible
        .saturating_sub(PROCESS_OVERSCAN_ROWS)
        .min(total_rows);
    let end = first_visible
        .saturating_add(viewport_rows)
        .saturating_add(PROCESS_OVERSCAN_ROWS * 2)
        .min(total_rows)
        .max(start);

    ProcessWindow {
        start,
        end,
        top_spacer_height: start as f32 * PROCESS_ROW_HEIGHT,
        bottom_spacer_height: total_rows.saturating_sub(end) as f32 * PROCESS_ROW_HEIGHT,
    }
}

#[cfg(test)]
mod tests {
    use super::{process_window, ProcessWindow, PROCESS_ROW_HEIGHT};

    #[test]
    fn process_window_keeps_scroll_geometry_for_large_tables() {
        let window = process_window(1_000, PROCESS_ROW_HEIGHT * 500.0, PROCESS_ROW_HEIGHT * 20.0);

        assert_eq!(window.start, 492);
        assert_eq!(window.end, 536);
        assert_eq!(window.top_spacer_height, 492.0 * PROCESS_ROW_HEIGHT);
        assert_eq!(window.bottom_spacer_height, 464.0 * PROCESS_ROW_HEIGHT);
    }

    #[test]
    fn process_window_handles_short_tables_without_spacers() {
        let window = process_window(5, 0.0, 0.0);

        assert_eq!(
            window,
            ProcessWindow {
                start: 0,
                end: 5,
                top_spacer_height: 0.0,
                bottom_spacer_height: 0.0,
            }
        );
    }
}
