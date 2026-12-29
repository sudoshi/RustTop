use std::time::{Duration, Instant};

use iced::font::{Font, Weight};
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::scrollable::{self, AbsoluteOffset};
use iced::widget::{button, column, container, row, text, text_input, Column, Row};
use iced::{window, Color, Element, Length, Padding, Size, Subscription, Theme};

use crate::alerts::{Alert, AlertEngine};
use crate::config::{
    LayoutPreset, PanelId, RuntimeOptions, MAX_WINDOW_OPACITY, MIN_WINDOW_OPACITY,
};
use crate::export::{append_history_snapshot, history_path, SystemSnapshot};
use crate::metrics::memory::MemoryMetrics;
use crate::metrics::network::NetworkMetrics;
use crate::metrics::process::{ProcessSignal, SortField};
use crate::metrics::SystemMetrics;
use crate::theme::glass::{
    glass_button_style, glass_keycap_style, window_backdrop_style, CARD_RADIUS,
};
use crate::theme::{self, GlassPalette};
use crate::ui::widgets::{
    cpu_cores::{cpu_cores_body, cpu_cores_preferred_height},
    disk_bar::{disk_body, disk_summary},
    gpu_view::{
        gpu_header_badges, gpu_panel_body, gpu_panel_summary, gpu_panel_title, gpu_vendor_accent,
    },
    graph::graph_body_view,
    header::header_view,
    liquid_glass::liquid_glass,
    network_view::{network_body, network_rate_pills},
    panel::{dock_bar_view, glass_panel_frame, DockItem, PanelChrome},
    power_sensors::sensors_panel_body,
    process_table::{
        process_table_body, ProcessTableViewOptions, PROCESS_ROW_HEIGHT, PROCESS_TABLE_SCROLL_ID,
    },
    utilization_gauges::utilization_gauges_body,
};

const FILTER_INPUT_ID: &str = "process_filter";

#[derive(Debug, Clone)]
pub enum Message {
    Tick,
    SortBy(SortField),
    FilterChanged(String),
    ApplySavedFilter(String),
    SelectProcess(usize),
    KeyPressed(KeyAction),
    ProcessTableScrolled { offset_y: f32, viewport_height: f32 },
    ToggleSettings,
    ApplyLayoutPreset(LayoutPreset),
    ToggleCompactMode,
    CycleTheme,
    ToggleTransparency,
    AdjustOpacity(f32),
    ToggleAlerts,
    ToggleTreeMode,
    ToggleProcessDetails,
    SetRightPanel(RightPanelView),
    ToggleContractPanel(PanelId),
    ToggleFocusPanel(PanelId),
    DockPanel(PanelId),
    UndockPanel(PanelId),
    RestoreAllPanels,
    CycleSplitRatio,
    WindowResized(Size),
    WindowClosing,
}

#[derive(Debug, Clone)]
pub enum KeyAction {
    Quit,
    FocusFilter,
    Escape,
    SelectUp,
    SelectDown,
    KillSelected,
    SortColumn(SortField),
    ToggleSortDirection,
    ToggleTreeMode,
    ToggleDetails,
    CycleSignal,
    SaveFilter,
    CycleSavedFilter,
    CycleColumnPreset,
    ToggleSettings,
    CycleLayoutPreset,
    ToggleCompactMode,
    CycleTheme,
    AdjustOpacity(f32),
    CycleSplitRatio,
    RestoreAllPanels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPanelView {
    Processes,
    Sensors,
}

pub struct RustTop {
    metrics: SystemMetrics,
    settings: RuntimeOptions,
    pub selected_process: Option<usize>,
    pending_kill_pid: Option<u32>,
    show_process_details: bool,
    selected_signal: ProcessSignal,
    saved_filter_index: Option<usize>,
    process_scroll_y: f32,
    process_viewport_height: f32,
    show_settings: bool,
    right_panel: RightPanelView,
    focused_panel: Option<PanelId>,
    window_size_dirty_since: Option<Instant>,
    last_history_write: Option<Instant>,
    alert_engine: AlertEngine,
    active_alerts: Vec<Alert>,
}

impl RustTop {
    pub fn new(settings: RuntimeOptions) -> Self {
        let mut metrics = SystemMetrics::new(
            settings.panels.gpu,
            settings.default_sort.clone(),
            settings.sort_ascending,
        );
        metrics.refresh();
        Self {
            metrics,
            settings,
            selected_process: None,
            pending_kill_pid: None,
            show_process_details: false,
            selected_signal: ProcessSignal::default_action(),
            saved_filter_index: None,
            process_scroll_y: 0.0,
            process_viewport_height: 0.0,
            show_settings: false,
            right_panel: RightPanelView::Processes,
            focused_panel: None,
            window_size_dirty_since: None,
            last_history_write: None,
            alert_engine: AlertEngine::new(),
            active_alerts: Vec::new(),
        }
    }

    fn palette(&self) -> GlassPalette {
        GlassPalette::from_theme(
            &self.settings.theme,
            self.settings.transparent_background,
            self.settings.window_opacity,
        )
    }

    fn is_contracted(&self, id: PanelId) -> bool {
        self.settings.contracted_panels.contains(&id)
    }

    fn is_docked(&self, id: PanelId) -> bool {
        self.settings.docked_panels.contains(&id)
    }

    fn is_panel_enabled(&self, id: PanelId) -> bool {
        match id {
            PanelId::Load => {
                self.settings.panels.cpu || self.settings.panels.gpu || self.settings.panels.memory
            }
            PanelId::Cpu | PanelId::Cores => self.settings.panels.cpu,
            PanelId::Gpu => self.settings.panels.gpu,
            PanelId::Network => self.settings.panels.network,
            PanelId::Memory => self.settings.panels.memory,
            PanelId::Storage => self.settings.panels.disk,
            PanelId::Workspace => self.effective_right_panel().is_some(),
        }
    }

    fn is_panel_visible(&self, id: PanelId) -> bool {
        self.is_panel_enabled(id) && !self.is_docked(id)
    }

    pub fn update(&mut self, message: Message) -> iced::Task<Message> {
        match message {
            Message::Tick => {
                self.metrics.refresh();
                let scroll_task = self.reconcile_process_view_after_refresh();
                self.active_alerts = self.alert_engine.evaluate(
                    &self.metrics,
                    &self.settings.alerts,
                    Instant::now(),
                );
                self.persist_history_if_due();
                self.flush_window_size_if_due(false);
                if let Some(task) = scroll_task {
                    return task;
                }
            }
            Message::SortBy(field) => {
                self.metrics.processes.toggle_sort(field);
                self.selected_process = None;
                self.pending_kill_pid = None;
                return self.reset_process_scroll();
            }
            Message::FilterChanged(filter) => {
                self.metrics.processes.filter = filter;
                self.selected_process = None;
                self.pending_kill_pid = None;
                self.saved_filter_index = None;
                return self.reset_process_scroll();
            }
            Message::ApplySavedFilter(filter) => {
                self.metrics.processes.filter = filter;
                self.saved_filter_index = self
                    .settings
                    .config
                    .process_table
                    .saved_filters
                    .iter()
                    .position(|saved| saved == &self.metrics.processes.filter);
                self.selected_process = None;
                self.pending_kill_pid = None;
                return self.reset_process_scroll();
            }
            Message::SelectProcess(index) => {
                if index < self.visible_process_count() {
                    self.selected_process = Some(index);
                    self.pending_kill_pid = None;
                }
            }
            Message::KeyPressed(action) => {
                return self.handle_key_action(action);
            }
            Message::ProcessTableScrolled {
                offset_y,
                viewport_height,
            } => {
                self.process_scroll_y = offset_y.max(0.0);
                self.process_viewport_height = viewport_height.max(0.0);
            }
            Message::ToggleSettings => {
                self.show_settings = !self.show_settings;
            }
            Message::ApplyLayoutPreset(preset) => {
                self.apply_layout_preset(preset);
            }
            Message::ToggleCompactMode => {
                self.toggle_compact_mode();
            }
            Message::CycleTheme => {
                self.cycle_theme();
            }
            Message::ToggleTransparency => {
                self.toggle_transparency();
            }
            Message::AdjustOpacity(delta) => {
                self.adjust_opacity(delta);
            }
            Message::ToggleAlerts => {
                self.toggle_alerts();
            }
            Message::ToggleTreeMode => {
                self.metrics.processes.toggle_tree_mode();
                self.selected_process = None;
                self.pending_kill_pid = None;
                return self.reset_process_scroll();
            }
            Message::ToggleProcessDetails => {
                self.show_process_details = !self.show_process_details;
                self.pending_kill_pid = None;
            }
            Message::SetRightPanel(panel) => {
                self.right_panel = panel;
            }
            Message::ToggleContractPanel(id) => {
                self.toggle_contract_panel(id);
            }
            Message::ToggleFocusPanel(id) => {
                if self.focused_panel == Some(id) {
                    self.focused_panel = None;
                } else {
                    self.settings.docked_panels.retain(|&p| p != id);
                    self.settings.contracted_panels.retain(|&p| p != id);
                    self.focused_panel = Some(id);
                    self.sync_panel_layout_config();
                }
            }
            Message::DockPanel(id) => {
                self.dock_panel(id);
            }
            Message::UndockPanel(id) => {
                self.undock_panel(id);
            }
            Message::RestoreAllPanels => {
                self.restore_all_panels();
            }
            Message::CycleSplitRatio => {
                self.cycle_split_ratio();
            }
            Message::WindowResized(size) => {
                self.record_window_resize(size);
            }
            Message::WindowClosing => {
                self.flush_window_size_if_due(true);
            }
        }
        iced::Task::none()
    }

    fn handle_key_action(&mut self, action: KeyAction) -> iced::Task<Message> {
        match action {
            KeyAction::Quit => {
                self.flush_window_size_if_due(true);
                std::process::exit(0);
            }
            KeyAction::FocusFilter => {
                return text_input::focus(text_input::Id::new(FILTER_INPUT_ID));
            }
            KeyAction::Escape => {
                if self.focused_panel.is_some() {
                    self.focused_panel = None;
                } else {
                    self.metrics.processes.filter.clear();
                    self.selected_process = None;
                    self.pending_kill_pid = None;
                }
            }
            KeyAction::SelectUp => {
                let count = self.visible_process_count();
                if count == 0 {
                    return iced::Task::none();
                }
                self.selected_process = Some(match self.selected_process {
                    Some(i) if i > 0 => i - 1,
                    Some(_) => 0,
                    None => 0,
                });
                self.pending_kill_pid = None;
                return self.scroll_selected_process_into_view();
            }
            KeyAction::SelectDown => {
                let count = self.visible_process_count();
                if count == 0 {
                    return iced::Task::none();
                }
                let max_idx = count.saturating_sub(1);
                self.selected_process = Some(match self.selected_process {
                    Some(i) if i < max_idx => i + 1,
                    Some(i) => i,
                    None => 0,
                });
                self.pending_kill_pid = None;
                return self.scroll_selected_process_into_view();
            }
            KeyAction::KillSelected => {
                if let Some(idx) = self.selected_process {
                    let filtered = self.metrics.processes.filtered_processes();
                    if let Some(proc_info) = filtered.get(idx) {
                        if self.pending_kill_pid == Some(proc_info.pid) {
                            if self
                                .metrics
                                .processes
                                .signal_process(proc_info.pid, self.selected_signal)
                                .unwrap_or(false)
                            {
                                self.selected_process = None;
                                self.pending_kill_pid = None;
                            }
                        } else {
                            self.pending_kill_pid = Some(proc_info.pid);
                        }
                    }
                }
            }
            KeyAction::SortColumn(field) => {
                self.metrics.processes.toggle_sort(field);
                self.selected_process = None;
                self.pending_kill_pid = None;
                return self.reset_process_scroll();
            }
            KeyAction::ToggleSortDirection => {
                self.metrics.processes.toggle_sort_direction();
                self.selected_process = None;
                self.pending_kill_pid = None;
                return self.reset_process_scroll();
            }
            KeyAction::ToggleTreeMode => {
                self.metrics.processes.toggle_tree_mode();
                self.selected_process = None;
                self.pending_kill_pid = None;
                return self.reset_process_scroll();
            }
            KeyAction::ToggleDetails => {
                self.show_process_details = !self.show_process_details;
                self.pending_kill_pid = None;
            }
            KeyAction::CycleSignal => {
                self.selected_signal = self.selected_signal.next();
                self.pending_kill_pid = None;
            }
            KeyAction::SaveFilter => {
                self.save_current_filter();
            }
            KeyAction::CycleSavedFilter => {
                self.cycle_saved_filter();
                return self.reset_process_scroll();
            }
            KeyAction::CycleColumnPreset => {
                self.cycle_process_columns();
            }
            KeyAction::ToggleSettings => {
                self.show_settings = !self.show_settings;
            }
            KeyAction::CycleLayoutPreset => {
                self.apply_layout_preset(self.settings.layout_preset.next());
            }
            KeyAction::ToggleCompactMode => {
                self.toggle_compact_mode();
            }
            KeyAction::CycleTheme => {
                self.cycle_theme();
            }
            KeyAction::AdjustOpacity(delta) => {
                self.adjust_opacity(delta);
            }
            KeyAction::CycleSplitRatio => {
                self.cycle_split_ratio();
            }
            KeyAction::RestoreAllPanels => {
                self.restore_all_panels();
            }
        }
        iced::Task::none()
    }

    fn toggle_contract_panel(&mut self, id: PanelId) {
        if let Some(pos) = self
            .settings
            .contracted_panels
            .iter()
            .position(|&p| p == id)
        {
            self.settings.contracted_panels.remove(pos);
        } else {
            self.settings.contracted_panels.push(id);
        }
        self.sync_panel_layout_config();
    }

    fn dock_panel(&mut self, id: PanelId) {
        if self.focused_panel == Some(id) {
            self.focused_panel = None;
        }
        self.settings.contracted_panels.retain(|&p| p != id);
        if !self.settings.docked_panels.contains(&id) {
            self.settings.docked_panels.push(id);
        }
        self.sync_panel_layout_config();
    }

    fn undock_panel(&mut self, id: PanelId) {
        self.settings.docked_panels.retain(|&p| p != id);
        self.settings.contracted_panels.retain(|&p| p != id);
        self.sync_panel_layout_config();
    }

    fn restore_all_panels(&mut self) {
        self.focused_panel = None;
        self.settings.docked_panels.clear();
        self.settings.contracted_panels.clear();
        self.sync_panel_layout_config();
    }

    fn cycle_split_ratio(&mut self) {
        self.settings.split_ratio = self.settings.split_ratio.next();
        self.settings.config.appearance.split_ratio = self.settings.split_ratio;
        self.persist_config();
    }

    fn sync_panel_layout_config(&mut self) {
        self.settings.config.appearance.contracted_panels = self.settings.contracted_panels.clone();
        self.settings.config.appearance.docked_panels = self.settings.docked_panels.clone();
        self.persist_config();
    }

    fn visible_process_count(&self) -> usize {
        self.metrics.processes.filtered_processes().len()
    }

    fn reset_process_scroll(&mut self) -> iced::Task<Message> {
        self.process_scroll_y = 0.0;
        scrollable::scroll_to(
            scrollable::Id::new(PROCESS_TABLE_SCROLL_ID),
            AbsoluteOffset { x: 0.0, y: 0.0 },
        )
    }

    fn scroll_selected_process_into_view(&mut self) -> iced::Task<Message> {
        let Some(index) = self.selected_process else {
            return iced::Task::none();
        };

        let viewport_height = if self.process_viewport_height > 0.0 {
            self.process_viewport_height
        } else {
            PROCESS_ROW_HEIGHT * 16.0
        };
        let current_top = self.process_scroll_y.max(0.0);
        let current_bottom = current_top + viewport_height;
        let row_top = index as f32 * PROCESS_ROW_HEIGHT;
        let row_bottom = row_top + PROCESS_ROW_HEIGHT;

        let target_y = if row_top < current_top {
            row_top
        } else if row_bottom > current_bottom {
            row_bottom - viewport_height
        } else {
            return iced::Task::none();
        }
        .max(0.0);

        self.process_scroll_y = target_y;
        scrollable::scroll_to(
            scrollable::Id::new(PROCESS_TABLE_SCROLL_ID),
            AbsoluteOffset {
                x: 0.0,
                y: target_y,
            },
        )
    }

    fn reconcile_process_view_after_refresh(&mut self) -> Option<iced::Task<Message>> {
        let visible = self.metrics.processes.filtered_processes();
        let count = visible.len();

        if self
            .pending_kill_pid
            .is_some_and(|pid| !visible.iter().any(|process| process.pid == pid))
        {
            self.pending_kill_pid = None;
        }

        if self.selected_process.is_some_and(|index| index >= count) {
            self.selected_process = count.checked_sub(1);
        }

        let viewport_height = if self.process_viewport_height > 0.0 {
            self.process_viewport_height
        } else {
            PROCESS_ROW_HEIGHT * 16.0
        };
        let content_height = count as f32 * PROCESS_ROW_HEIGHT;
        let max_scroll = (content_height - viewport_height).max(0.0);
        if self.process_scroll_y > max_scroll {
            self.process_scroll_y = max_scroll;
            return Some(scrollable::scroll_to(
                scrollable::Id::new(PROCESS_TABLE_SCROLL_ID),
                AbsoluteOffset {
                    x: 0.0,
                    y: max_scroll,
                },
            ));
        }

        None
    }

    fn save_current_filter(&mut self) {
        let filter = self.metrics.processes.filter.trim().to_string();
        if filter.is_empty() {
            return;
        }

        if let Some(existing_index) = self
            .settings
            .config
            .process_table
            .saved_filters
            .iter()
            .position(|saved| saved == &filter)
        {
            self.saved_filter_index = Some(existing_index);
            return;
        }

        self.settings
            .config
            .process_table
            .saved_filters
            .push(filter);
        self.saved_filter_index = self
            .settings
            .config
            .process_table
            .saved_filters
            .len()
            .checked_sub(1);
        self.persist_config();
    }

    fn cycle_saved_filter(&mut self) {
        let saved_filters = &self.settings.config.process_table.saved_filters;
        if saved_filters.is_empty() {
            return;
        }

        let next_index = self
            .saved_filter_index
            .map(|index| (index + 1) % saved_filters.len())
            .unwrap_or(0);

        self.metrics.processes.filter = saved_filters[next_index].clone();
        self.saved_filter_index = Some(next_index);
        self.selected_process = None;
        self.pending_kill_pid = None;
    }

    fn cycle_process_columns(&mut self) {
        self.settings.process_columns = self.settings.process_columns.next_preset();
        self.settings.config.process_table.columns = self.settings.process_columns.to_names();
        self.pending_kill_pid = None;
        self.persist_config();
    }

    fn apply_layout_preset(&mut self, preset: LayoutPreset) {
        self.settings.layout_preset = preset;
        self.settings.panels = preset.apply_to(self.settings.config.panels.clone());
        if !self.settings.gpu_allowed {
            self.settings.panels.gpu = false;
        }
        self.settings.config.appearance.layout_preset = preset.config_value().to_string();
        self.focused_panel = None;
        self.pending_kill_pid = None;
        self.persist_config();
    }

    fn toggle_compact_mode(&mut self) {
        self.settings.compact_mode = !self.settings.compact_mode;
        self.settings.config.appearance.compact_mode = self.settings.compact_mode;
        self.pending_kill_pid = None;
        self.persist_config();
    }

    fn cycle_theme(&mut self) {
        self.settings.theme = theme::next_theme(&self.settings.theme).to_string();
        self.settings.config.appearance.theme = self.settings.theme.clone();
        self.persist_config();
    }

    fn toggle_transparency(&mut self) {
        self.settings.transparent_background = !self.settings.transparent_background;
        self.settings.config.appearance.transparent_background =
            self.settings.transparent_background;
        self.persist_config();
    }

    fn adjust_opacity(&mut self, delta: f32) {
        let updated =
            (self.settings.window_opacity + delta).clamp(MIN_WINDOW_OPACITY, MAX_WINDOW_OPACITY);
        let rounded = (updated * 100.0).round() / 100.0;
        self.settings.window_opacity = rounded;
        self.settings.config.appearance.window_opacity = rounded;
        self.persist_config();
    }

    fn toggle_alerts(&mut self) {
        self.settings.alerts.enabled = !self.settings.alerts.enabled;
        self.settings.config.alerts.enabled = self.settings.alerts.enabled;
        self.alert_engine = AlertEngine::new();
        self.active_alerts.clear();
        self.persist_config();
    }

    fn persist_history_if_due(&mut self) {
        if !self.settings.history.enabled {
            return;
        }

        let now = Instant::now();
        let interval_seconds = self.settings.history.interval_seconds.max(1);
        if self
            .last_history_write
            .is_some_and(|last| now.duration_since(last).as_secs() < interval_seconds)
        {
            return;
        }

        let snapshot =
            SystemSnapshot::from_metrics_with_alerts(&self.metrics, self.active_alerts.clone());
        let path = history_path(self.settings.history.path.as_deref());
        if let Err(error) =
            append_history_snapshot(&path, &snapshot, self.settings.history.retention_samples)
        {
            eprintln!("{error}");
        } else {
            self.last_history_write = Some(now);
        }
    }

    fn record_window_resize(&mut self, size: Size) {
        if !size.width.is_finite()
            || !size.height.is_finite()
            || size.width < 100.0
            || size.height < 100.0
        {
            return;
        }

        let width = size.width.round().max(self.settings.window.min_width);
        let height = size.height.round().max(self.settings.window.min_height);
        if (self.settings.window.width - width).abs() < 0.5
            && (self.settings.window.height - height).abs() < 0.5
        {
            return;
        }

        self.settings.window.width = width;
        self.settings.window.height = height;
        self.settings.config.window.width = width;
        self.settings.config.window.height = height;
        self.window_size_dirty_since = Some(Instant::now());
    }

    fn flush_window_size_if_due(&mut self, force: bool) {
        let Some(since) = self.window_size_dirty_since else {
            return;
        };
        if force || since.elapsed() >= Duration::from_millis(400) {
            self.window_size_dirty_since = None;
            self.persist_config();
        }
    }

    fn persist_config(&self) {
        if let Some(path) = self.settings.config_path.as_ref() {
            if let Err(error) = self.settings.config.write_to_path(path) {
                eprintln!("{error}");
            }
        }
    }

    fn build_panel<'a>(
        &'a self,
        id: PanelId,
        palette: GlassPalette,
        focused: bool,
    ) -> Element<'a, Message> {
        let m = &self.metrics;
        let contracted = self.is_contracted(id);

        match id {
            PanelId::Load => {
                let body = utilization_gauges_body(
                    &m.cpu,
                    &m.gpu,
                    &m.memory,
                    self.settings.panels.cpu,
                    self.settings.panels.gpu,
                    self.settings.panels.memory,
                    palette,
                );
                let summary = if contracted {
                    Some(format!(
                        "CPU {:.0}% • RAM {:.0}%",
                        m.cpu.global_usage, m.memory.mem_usage_percent
                    ))
                } else {
                    None
                };
                glass_panel_frame(
                    PanelChrome {
                        id,
                        title: "System Load".to_string(),
                        accent: palette.accent_cyan,
                        summary,
                        extra_header: None,
                        contracted,
                        focused,
                        palette,
                    },
                    body,
                )
            }
            PanelId::Cpu => {
                let cpu_history = m.cpu.history.values();
                let body = graph_body_view(&cpu_history, 100.0, palette.cpu_color, palette);
                let side_by_side = !focused && self.is_panel_visible(PanelId::Memory);
                let title = if side_by_side {
                    "CPU".to_string()
                } else {
                    format!("CPU — {}", m.cpu.brand)
                };
                glass_panel_frame(
                    PanelChrome {
                        id,
                        title,
                        accent: palette.cpu_color,
                        summary: Some(format!("{:.1}%", m.cpu.global_usage)),
                        extra_header: None,
                        contracted,
                        focused,
                        palette,
                    },
                    body,
                )
            }
            PanelId::Cores => {
                let peak = m.cpu.per_core_usage.iter().copied().fold(0.0_f32, f32::max);
                let body = cpu_cores_body(&m.cpu, palette);
                glass_panel_frame(
                    PanelChrome {
                        id,
                        title: format!("CPU Cores ({})", m.cpu.core_count),
                        accent: palette.cpu_color,
                        summary: Some(format!(
                            "Avg {:.0}% • Peak {:.0}%",
                            m.cpu.global_usage, peak
                        )),
                        extra_header: None,
                        contracted,
                        focused,
                        palette,
                    },
                    body,
                )
            }
            PanelId::Gpu => {
                let accent = gpu_vendor_accent(&m.gpu, palette);
                let body = gpu_panel_body(&m.gpu, palette);
                glass_panel_frame(
                    PanelChrome {
                        id,
                        title: gpu_panel_title(&m.gpu),
                        accent,
                        summary: if contracted {
                            Some(gpu_panel_summary(&m.gpu))
                        } else {
                            None
                        },
                        extra_header: gpu_header_badges(&m.gpu, palette),
                        contracted,
                        focused,
                        palette,
                    },
                    body,
                )
            }
            PanelId::Network => {
                let body = network_body(&m.network, palette, focused);
                glass_panel_frame(
                    PanelChrome {
                        id,
                        title: "Net".to_string(),
                        accent: palette.net_rx_color,
                        summary: None,
                        extra_header: Some(network_rate_pills(&m.network, palette)),
                        contracted,
                        focused,
                        palette,
                    },
                    body,
                )
            }
            PanelId::Memory => {
                let mem_history = m.memory.mem_history.values();
                let body = graph_body_view(&mem_history, 100.0, palette.mem_color, palette);
                let summary = if focused || contracted {
                    format!(
                        "{:.0}% • {} / {}",
                        m.memory.mem_usage_percent,
                        MemoryMetrics::format_bytes(m.memory.used_mem),
                        MemoryMetrics::format_bytes(m.memory.total_mem),
                    )
                } else {
                    format!(
                        "{:.0}% • {}",
                        m.memory.mem_usage_percent,
                        MemoryMetrics::format_bytes(m.memory.used_mem),
                    )
                };
                glass_panel_frame(
                    PanelChrome {
                        id,
                        title: "Memory".to_string(),
                        accent: palette.mem_color,
                        summary: Some(summary),
                        extra_header: None,
                        contracted,
                        focused,
                        palette,
                    },
                    body,
                )
            }
            PanelId::Storage => {
                let body = disk_body(&m.disk, palette);
                glass_panel_frame(
                    PanelChrome {
                        id,
                        title: "Storage".to_string(),
                        accent: palette.accent_orange,
                        summary: Some(disk_summary(&m.disk)),
                        extra_header: None,
                        contracted,
                        focused,
                        palette,
                    },
                    body,
                )
            }
            PanelId::Workspace => self.build_workspace_panel(palette, focused),
        }
    }

    fn build_workspace_panel<'a>(
        &'a self,
        palette: GlassPalette,
        focused: bool,
    ) -> Element<'a, Message> {
        let m = &self.metrics;
        let active_panel = self
            .effective_right_panel()
            .unwrap_or(RightPanelView::Processes);
        let contracted = self.is_contracted(PanelId::Workspace);

        let mut tabs = Row::new().spacing(5).align_y(iced::Alignment::Center);
        if self.settings.panels.processes {
            tabs = tabs.push(right_panel_tab(
                format!("Processes ({})", m.processes.total_count),
                RightPanelView::Processes,
                active_panel,
                palette,
            ));
        }
        if self.settings.panels.sensors {
            tabs = tabs.push(right_panel_tab(
                format!("Sensors ({})", m.sensors.components.len()),
                RightPanelView::Sensors,
                active_panel,
                palette,
            ));
        }

        let (title, accent, summary, body) = match active_panel {
            RightPanelView::Processes => (
                if m.processes.tree_mode {
                    "Tasks • Tree".to_string()
                } else {
                    "Tasks".to_string()
                },
                palette.accent_blue,
                if contracted {
                    Some(format!(
                        "{} total • {} run",
                        m.processes.total_count, m.processes.running_count
                    ))
                } else {
                    None
                },
                process_table_body(
                    &m.processes,
                    ProcessTableViewOptions {
                        selected: self.selected_process,
                        pending_kill_pid: self.pending_kill_pid,
                        pending_signal_label: self.selected_signal.label(),
                        saved_filters: &self.settings.config.process_table.saved_filters,
                        columns: &self.settings.process_columns,
                        scroll_y: self.process_scroll_y,
                        viewport_height: self.process_viewport_height,
                        show_details: self.show_process_details,
                        palette,
                    },
                ),
            ),
            RightPanelView::Sensors => (
                "Thermal".to_string(),
                palette.accent_yellow,
                m.sensors
                    .highest_temperature()
                    .map(|v| format!("{v:.0}°C max")),
                sensors_panel_body(&m.sensors, palette),
            ),
        };

        glass_panel_frame(
            PanelChrome {
                id: PanelId::Workspace,
                title,
                accent,
                summary,
                extra_header: Some(tabs.into()),
                contracted,
                focused,
                palette,
            },
            body,
        )
    }

    fn dock_items(&self, palette: GlassPalette) -> Vec<DockItem> {
        let m = &self.metrics;
        self.settings
            .docked_panels
            .iter()
            .copied()
            .filter(|&id| self.is_panel_enabled(id))
            .map(|id| {
                let (live_value, accent) = match id {
                    PanelId::Load => (
                        format!(
                            "{:.0}% / {:.0}%",
                            m.cpu.global_usage, m.memory.mem_usage_percent
                        ),
                        palette.accent_cyan,
                    ),
                    PanelId::Cpu => (format!("{:.1}%", m.cpu.global_usage), palette.cpu_color),
                    PanelId::Cores => (format!("{} cores", m.cpu.core_count), palette.cpu_color),
                    PanelId::Gpu => (
                        gpu_panel_summary(&m.gpu),
                        gpu_vendor_accent(&m.gpu, palette),
                    ),
                    PanelId::Network => (
                        format!(
                            "↓{} ↑{}",
                            NetworkMetrics::format_rate(m.network.total_rx_rate),
                            NetworkMetrics::format_rate(m.network.total_tx_rate)
                        ),
                        palette.net_rx_color,
                    ),
                    PanelId::Memory => (
                        format!("{:.0}%", m.memory.mem_usage_percent),
                        palette.mem_color,
                    ),
                    PanelId::Storage => (disk_summary(&m.disk), palette.accent_orange),
                    PanelId::Workspace => (
                        format!("{} tasks", m.processes.total_count),
                        palette.accent_blue,
                    ),
                };
                DockItem {
                    id,
                    label: id.label(),
                    live_value,
                    accent,
                }
            })
            .collect()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let m = &self.metrics;
        let palette = self.palette();
        let panel_spacing = if self.settings.compact_mode { 7 } else { 10 };
        let outer_padding = if self.settings.compact_mode {
            Padding::from([6, 8])
        } else {
            Padding::from([10, 12])
        };

        let header = header_view(m, &self.active_alerts, palette, self.show_settings);

        // Main workspace: either a single Focused panel OR the dynamically reflowing multi-panel grid
        let main_content: Element<'_, Message> =
            if let Some(focused_id) = self.focused_panel.filter(|&id| self.is_panel_enabled(id)) {
                container(self.build_panel(focused_id, palette, true))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            } else {
                let mut left_panel = Column::new().spacing(panel_spacing).height(Length::Fill);
                let mut has_left = false;

                if self.is_panel_visible(PanelId::Load) {
                    let load_height = if self.is_contracted(PanelId::Load) {
                        Length::Shrink
                    } else {
                        Length::Fixed(146.0)
                    };
                    left_panel = left_panel.push(
                        container(self.build_panel(PanelId::Load, palette, false))
                            .width(Length::Fill)
                            .height(load_height),
                    );
                    has_left = true;
                }

                // CPU + Memory side-by-side row (each reclaims full width if the other is docked)
                let mut cpu_mem_row = Row::new().spacing(panel_spacing);
                let mut has_cpu_mem = false;
                let mut cpu_mem_all_contracted = true;

                if self.is_panel_visible(PanelId::Cpu) {
                    let cpu_contracted = self.is_contracted(PanelId::Cpu);
                    if !cpu_contracted {
                        cpu_mem_all_contracted = false;
                    }
                    cpu_mem_row = cpu_mem_row.push(
                        container(self.build_panel(PanelId::Cpu, palette, false))
                            .width(Length::FillPortion(1))
                            .height(if cpu_contracted {
                                Length::Shrink
                            } else {
                                Length::Fill
                            }),
                    );
                    has_cpu_mem = true;
                }

                if self.is_panel_visible(PanelId::Memory) {
                    let mem_contracted = self.is_contracted(PanelId::Memory);
                    if !mem_contracted {
                        cpu_mem_all_contracted = false;
                    }
                    cpu_mem_row = cpu_mem_row.push(
                        container(self.build_panel(PanelId::Memory, palette, false))
                            .width(Length::FillPortion(1))
                            .height(if mem_contracted {
                                Length::Shrink
                            } else {
                                Length::Fill
                            }),
                    );
                    has_cpu_mem = true;
                }

                if has_cpu_mem {
                    let row_height = if cpu_mem_all_contracted {
                        Length::Shrink
                    } else {
                        Length::FillPortion(3)
                    };
                    left_panel = left_panel.push(
                        container(cpu_mem_row)
                            .width(Length::Fill)
                            .height(row_height),
                    );
                    has_left = true;
                }

                if self.is_panel_visible(PanelId::Cores) {
                    let cores_height = if self.is_contracted(PanelId::Cores) {
                        Length::Shrink
                    } else {
                        Length::Fixed(cpu_cores_preferred_height(&m.cpu))
                    };
                    left_panel = left_panel.push(
                        container(self.build_panel(PanelId::Cores, palette, false))
                            .width(Length::Fill)
                            .height(cores_height),
                    );
                    has_left = true;
                }

                if self.is_panel_visible(PanelId::Gpu) {
                    let gpu_height = if self.is_contracted(PanelId::Gpu) {
                        Length::Shrink
                    } else {
                        Length::FillPortion(4)
                    };
                    left_panel = left_panel.push(
                        container(self.build_panel(PanelId::Gpu, palette, false))
                            .width(Length::Fill)
                            .height(gpu_height),
                    );
                    has_left = true;
                }

                // Dynamic bottom row: Network and full-height Storage side-by-side
                let mut bottom_row = Row::new().spacing(panel_spacing);
                let mut has_bottom_content = false;
                let mut bottom_all_contracted = true;

                if self.is_panel_visible(PanelId::Network) {
                    let net_contracted = self.is_contracted(PanelId::Network);
                    if !net_contracted {
                        bottom_all_contracted = false;
                    }
                    bottom_row = bottom_row.push(
                        container(self.build_panel(PanelId::Network, palette, false))
                            .width(Length::FillPortion(1))
                            .height(if net_contracted {
                                Length::Shrink
                            } else {
                                Length::Fill
                            }),
                    );
                    has_bottom_content = true;
                }

                if self.is_panel_visible(PanelId::Storage) {
                    let disk_contracted = self.is_contracted(PanelId::Storage);
                    if !disk_contracted {
                        bottom_all_contracted = false;
                    }
                    bottom_row = bottom_row.push(
                        container(self.build_panel(PanelId::Storage, palette, false))
                            .width(Length::FillPortion(1))
                            .height(if disk_contracted {
                                Length::Shrink
                            } else {
                                Length::Fill
                            }),
                    );
                    has_bottom_content = true;
                }

                if has_bottom_content {
                    let bottom_height = if bottom_all_contracted {
                        Length::Shrink
                    } else {
                        Length::FillPortion(7)
                    };
                    left_panel = left_panel.push(
                        container(bottom_row)
                            .width(Length::Fill)
                            .height(bottom_height),
                    );
                    has_left = true;
                }

                let has_right = self.is_panel_visible(PanelId::Workspace);
                let (left_portion, right_portion) = self.settings.split_ratio.portions();

                if !has_left && !has_right {
                    let empty_card = liquid_glass(
                        column![
                        text("All panels are docked")
                            .size(15)
                            .font(Font {
                                weight: Weight::Semibold,
                                ..Font::DEFAULT
                            })
                            .color(palette.text_primary),
                        text("Click any live pill in the Liquid Glass Dock below to bring it back.")
                            .size(12)
                            .color(palette.text_secondary),
                        button(text("Restore Workspace").size(12).font(Font {
                            weight: Weight::Semibold,
                            ..Font::DEFAULT
                        }))
                        .on_press(Message::RestoreAllPanels)
                        .padding(Padding::from([7, 16]))
                        .style(move |_theme: &Theme, status| {
                            glass_button_style(palette, true, palette.accent_cyan, status)
                        }),
                    ]
                        .spacing(10)
                        .align_x(iced::Alignment::Center),
                        palette,
                    )
                    .radius(CARD_RADIUS)
                    .bezel(22.0)
                    .padding(Padding::from([24, 32]))
                    .width(Length::Shrink)
                    .height(Length::Shrink);

                    container(empty_card)
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .into()
                } else {
                    let mut main_row = Row::new().spacing(panel_spacing).height(Length::Fill);

                    if has_left {
                        let w = if has_right {
                            Length::FillPortion(left_portion)
                        } else {
                            Length::Fill
                        };
                        main_row = main_row.push(left_panel.width(w));
                    }

                    if has_right {
                        let w = if has_left {
                            Length::FillPortion(right_portion)
                        } else {
                            Length::Fill
                        };
                        let right_height = if self.is_contracted(PanelId::Workspace) {
                            Length::Shrink
                        } else {
                            Length::Fill
                        };
                        main_row = main_row.push(
                            container(self.build_panel(PanelId::Workspace, palette, false))
                                .width(w)
                                .height(right_height),
                        );
                    }

                    container(main_row)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                }
            };

        let help_bar = liquid_glass(
            row![
                help_key("q", "Quit", palette),
                help_key(",", "Customize", palette),
                help_key("g", theme::theme_label(&self.settings.theme), palette),
                help_key("[ ]", "Glass", palette),
                help_key("{ }", self.settings.split_ratio.label(), palette),
                help_key("0", "Restore", palette),
                help_key("/", "Filter", palette),
                help_key("Esc", "Back", palette),
                help_key("↑↓", "Select", palette),
                help_key("Del", "Kill", palette),
                help_key("s", self.selected_signal.label(), palette),
                help_key("c", self.settings.process_columns.label(), palette),
                help_key("l", self.settings.layout_preset.label(), palette),
                help_key("t", "Tree", palette),
                help_key("Enter", "Details", palette),
            ]
            .spacing(10)
            .align_y(iced::Alignment::Center),
            palette,
        )
        .radius(14.0)
        .bezel(12.0)
        .padding(Padding::from([5, 13]))
        .width(Length::Fill)
        .height(Length::Shrink);

        let has_modified_panels = !self.settings.docked_panels.is_empty()
            || !self.settings.contracted_panels.is_empty()
            || self.focused_panel.is_some();

        let mut content = Column::new().spacing(panel_spacing).push(header);
        if self.show_settings {
            content = content.push(crate::ui::widgets::settings_panel::settings_panel_view(
                &self.settings,
                has_modified_panels,
                palette,
            ));
        }
        content = content.push(main_content);

        let docked_items = self.dock_items(palette);
        if !docked_items.is_empty() {
            content = content.push(dock_bar_view(docked_items, palette));
        }

        content = content.push(help_bar);

        container(content)
            .padding(outer_padding)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_theme: &Theme| window_backdrop_style(palette))
            .into()
    }

    fn effective_right_panel(&self) -> Option<RightPanelView> {
        match self.right_panel {
            RightPanelView::Processes if self.settings.panels.processes => {
                Some(RightPanelView::Processes)
            }
            RightPanelView::Sensors if self.settings.panels.sensors => {
                Some(RightPanelView::Sensors)
            }
            _ if self.settings.panels.processes => Some(RightPanelView::Processes),
            _ if self.settings.panels.sensors => Some(RightPanelView::Sensors),
            _ => None,
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(self.settings.refresh_interval).map(|_| Message::Tick),
            keyboard::on_key_press(handle_key_press),
            window::resize_events().map(|(_id, size)| Message::WindowResized(size)),
            window::close_requests().map(|_id| Message::WindowClosing),
        ])
    }

    pub fn theme(&self) -> Theme {
        theme::app_theme(&self.settings.theme)
    }

    pub fn style(&self, _theme: &Theme) -> iced::application::Appearance {
        let palette = self.palette();
        iced::application::Appearance {
            background_color: if self.settings.transparent_background {
                Color::TRANSPARENT
            } else {
                palette.window_base
            },
            text_color: palette.text_primary,
        }
    }
}

impl Drop for RustTop {
    fn drop(&mut self) {
        self.flush_window_size_if_due(true);
    }
}

fn help_key<'a>(key: &'a str, label: &'a str, palette: GlassPalette) -> Element<'a, Message> {
    row![
        container(
            text(key)
                .size(10)
                .font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                })
                .color(palette.text_primary),
        )
        .padding(Padding::from([1, 5]))
        .style(move |_theme: &Theme| glass_keycap_style(palette)),
        text(label).size(10).color(palette.text_secondary),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center)
    .into()
}

fn right_panel_tab<'a>(
    label: String,
    panel: RightPanelView,
    active_panel: RightPanelView,
    palette: GlassPalette,
) -> Element<'a, Message> {
    let active = panel == active_panel;
    button(text(label).size(10.5).font(Font {
        weight: if active {
            Weight::Semibold
        } else {
            Weight::Medium
        },
        ..Font::DEFAULT
    }))
    .on_press(Message::SetRightPanel(panel))
    .padding(Padding::from([2, 9]))
    .style(move |_theme: &Theme, status| {
        glass_button_style(palette, active, palette.accent_cyan, status)
    })
    .into()
}

fn handle_key_press(key: Key, modifiers: Modifiers) -> Option<Message> {
    use keyboard::key::Named;

    match key {
        Key::Character(ref c) if c.as_str() == "q" && modifiers.command() => {
            Some(Message::KeyPressed(KeyAction::Quit))
        }
        Key::Character(ref c) if c.as_str() == "q" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::Quit))
        }
        Key::Character(ref c) if c.as_str() == "," && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::ToggleSettings))
        }
        Key::Character(ref c) if c.as_str() == "l" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::CycleLayoutPreset))
        }
        Key::Character(ref c) if c.as_str() == "m" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::ToggleCompactMode))
        }
        Key::Character(ref c) if c.as_str() == "g" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::CycleTheme))
        }
        Key::Character(ref c) if c.as_str() == "[" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::AdjustOpacity(-0.08)))
        }
        Key::Character(ref c) if c.as_str() == "]" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::AdjustOpacity(0.08)))
        }
        Key::Character(ref c) if matches!(c.as_str(), "{" | "}") => {
            Some(Message::KeyPressed(KeyAction::CycleSplitRatio))
        }
        Key::Character(ref c) if c.as_str() == "0" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::RestoreAllPanels))
        }
        Key::Character(ref c) if c.as_str() == "/" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::FocusFilter))
        }
        Key::Named(Named::Escape) => Some(Message::KeyPressed(KeyAction::Escape)),
        Key::Named(Named::ArrowUp) => Some(Message::KeyPressed(KeyAction::SelectUp)),
        Key::Named(Named::ArrowDown) => Some(Message::KeyPressed(KeyAction::SelectDown)),
        Key::Character(ref c) if c.as_str() == "k" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::KillSelected))
        }
        Key::Named(Named::Delete) => Some(Message::KeyPressed(KeyAction::KillSelected)),
        Key::Character(ref c) if c.as_str() == "s" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::CycleSignal))
        }
        Key::Character(ref c) if c.as_str() == "f" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::CycleSavedFilter))
        }
        Key::Character(ref c) if c.as_str() == "w" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::SaveFilter))
        }
        Key::Character(ref c) if c.as_str() == "c" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::CycleColumnPreset))
        }
        Key::Named(Named::Enter) => Some(Message::KeyPressed(KeyAction::ToggleDetails)),
        Key::Character(ref c) if c.as_str() == "t" && modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::ToggleTreeMode))
        }
        Key::Named(Named::F1) => Some(Message::KeyPressed(KeyAction::SortColumn(SortField::Pid))),
        Key::Named(Named::F2) => Some(Message::KeyPressed(KeyAction::SortColumn(SortField::Name))),
        Key::Named(Named::F3) => Some(Message::KeyPressed(KeyAction::SortColumn(SortField::Cpu))),
        Key::Named(Named::F4) => Some(Message::KeyPressed(KeyAction::SortColumn(
            SortField::Memory,
        ))),
        Key::Named(Named::F5) => Some(Message::KeyPressed(KeyAction::SortColumn(
            SortField::Status,
        ))),
        Key::Named(Named::Tab) if modifiers.is_empty() => {
            Some(Message::KeyPressed(KeyAction::ToggleSortDirection))
        }
        _ => None,
    }
}
