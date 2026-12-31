//! Process tools use the existing detail area. There is no signal action in
//! this panel. Following an individual returns to the normal process table.
use super::{
    compare::{amount, METRICS},
    families::{self, Row},
    tools::Tool,
    watch::{self, Track, Watchlist},
    *,
};
use iced::keyboard::{key::Named, Key as K};

const PAGE: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Inspect,
    Groups,
    Ranked,
    Watches,
}
const TABS: [(Tab, &str); 4] = [
    (Tab::Inspect, "I   Inspect"),
    (Tab::Groups, "G   Apps"),
    (Tab::Ranked, "J   Ranked"),
    (Tab::Watches, "W   Watchlist"),
];

pub(super) struct Pane {
    tab: Tab,
    source: Arc<Sample>,
    frozen: bool,
    metric: usize,
    containers: bool,
    expanded: Option<Key>,
    cursor: Option<(bool, Key)>,
    rows: Vec<Row>,
    info: Option<Track>,
}

impl Pane {
    fn can_group_containers(&self) -> bool {
        self.tab == Tab::Groups
            && (self.containers || self.source.tasks.iter().any(|p| p.container.is_some()))
    }

    fn cursor(&self) -> usize {
        self.rows
            .iter()
            .position(|r| Some(r.id()) == self.cursor)
            .unwrap_or(0)
    }
    fn start(&self) -> usize {
        self.cursor() / PAGE * PAGE
    }
    fn move_by(&mut self, by: isize) {
        let i = self
            .cursor()
            .saturating_add_signed(by)
            .min(self.rows.len().saturating_sub(1));
        self.cursor = self.rows.get(i).map(Row::id);
    }
    fn rebuild(&mut self, watches: &Watchlist) {
        let s = &self.source;
        self.rows = match self.tab {
            Tab::Inspect => vec![],
            Tab::Groups if self.containers => families::containers(s, self.metric, self.expanded),
            Tab::Ranked | Tab::Groups => {
                families::ranked(s, self.metric, self.tab == Tab::Groups, self.expanded)
            }
            Tab::Watches => watches
                .0
                .iter()
                .map(|t| {
                    let mut row = Row::task(
                        s.find(t.key()).unwrap_or(&t.last.task),
                        compare::value(s, t.key(), self.metric),
                    );
                    row.state = Some(t.state(s));
                    row
                })
                .collect(),
        };
        self.cursor = self.rows.get(self.cursor()).map(Row::id);
    }

    fn advance(&mut self, s: &Arc<Sample>, watches: &Watchlist) {
        if self.frozen {
            return;
        }
        self.source = s.clone();
        if let Some(info) = &mut self.info {
            info.update(s)
        }
        if self.tab != Tab::Inspect {
            self.rebuild(watches);
        }
    }
}

impl Tool {
    pub(super) fn update_processes(&mut self, s: &Arc<Sample>, watches: &Watchlist) {
        match self {
            Tool::Processes(panel) => panel.advance(s, watches),
            Tool::Help(Some(previous)) => previous.update_processes(s, watches),
            _ => {}
        }
    }
}

fn tab_rect(b: Rect, i: usize, y: f32) -> Rect {
    let w = (b.width - 54.) / 4.;
    r(b.x + 18. + (w + 6.) * i as f32, b.y + y, w, 29.)
}
fn row_rect(b: Rect, i: usize) -> Rect {
    r(b.x + 12., b.y + 151. + 34. * i as f32, b.width - 24., 32.)
}
fn containers_button(b: Rect) -> Rect {
    r(b.x + 188., b.y + 123., 136., 25.)
}
fn watch_button(b: Rect) -> Rect {
    r(b.x + 18., b.y + b.height - 52., 156., 32.)
}
fn follow_button(b: Rect) -> Rect {
    r(b.x + b.width - 197., b.y + b.height - 52., 179., 32.)
}

#[derive(Clone, Copy)]
enum Action {
    Tab(Tab),
    Metric(usize),
    Row(usize),
    Watch,
    Containers,
    Follow,
}

impl App {
    pub(super) fn inspector_button(&self) -> Option<Rect> {
        (self.selected.is_some()
            && !self.mini
            && !self.edit
            && self.drawer().is_none()
            && self.detail.is_none()
            && self.hold.is_none()
            && self.tool.is_none())
        .then(|| {
            let b = self.processes();
            r(b.x + 155., b.y + 11., 116., 30.)
        })
    }

    pub(super) fn open_processes(&mut self, tab: Tab) {
        let at = self.held();
        let i = self.log.data.partition_point(|s| s.ms < at);
        let Some(sample) = self.log.data.get(i).cloned() else {
            return;
        };
        let info = self
            .selected
            .and_then(|k| Track::at(&self.log, k, at, self.watches.get(k), self.anchor));
        let mut panel = Pane {
            tab: if tab == Tab::Inspect && self.selected.is_none() {
                Tab::Ranked
            } else {
                tab
            },
            source: sample,
            frozen: self.hold.is_some() || self.replay.is_some(),
            metric: 0,
            containers: false,
            expanded: None,
            cursor: self.selected.map(|k| (false, k)),
            rows: vec![],
            info,
        };
        panel.rebuild(&self.watches);
        self.show_tool(Tool::Processes(Box::new(panel)));
    }

    fn inspector_hit(&self, panel: &Pane, q: Point) -> Option<Action> {
        let b = self.processes();
        for (i, (tab, _)) in TABS.into_iter().enumerate() {
            if tab_rect(b, i, 52.).contains(q) {
                return Some(Action::Tab(tab));
            }
        }
        if panel.tab == Tab::Inspect {
            let info = panel.info.as_ref()?;
            if info.key().1 == 0 {
                return None;
            }
            if watch_button(b).contains(q)
                && (self.watches.get(info.key()).is_some() || self.watches.0.len() < watch::LIMIT)
            {
                return Some(Action::Watch);
            }
            if follow_button(b).contains(q) {
                return Some(Action::Follow);
            }
            return None;
        }
        if panel.can_group_containers() && containers_button(b).contains(q) {
            return Some(Action::Containers);
        }
        if let Some(i) = (0..4).find(|&i| tab_rect(b, i, 91.).contains(q)) {
            return Some(Action::Metric(i));
        }
        let start = panel.start();
        (0..PAGE.min(panel.rows.len().saturating_sub(start)))
            .find(|&i| row_rect(b, i).contains(q))
            .map(|i| Action::Row(start + i))
    }
    pub(super) fn process_pointer(&self, panel: &Pane, q: Point) -> bool {
        self.inspector_hit(panel, q).is_some()
    }

    pub(super) fn process_input(&mut self, msg: &Msg) {
        if !matches!(msg, Msg::Down(_) | Msg::Key(_) | Msg::Wheel(_, _)) {
            return;
        }
        let Some(Tool::Processes(mut panel)) = self.tool.take() else {
            return;
        };
        let action = match msg {
            Msg::Down(q) => self.inspector_hit(&panel, *q),
            Msg::Wheel(_, n) => {
                panel.move_by(*n as isize);
                None
            }
            Msg::Key(k) => match k.as_ref() {
                K::Character("i") => Some(Action::Tab(Tab::Inspect)),
                K::Character("g") => Some(Action::Tab(Tab::Groups)),
                K::Character("h") if panel.can_group_containers() => Some(Action::Containers),
                K::Character("j") => Some(Action::Tab(Tab::Ranked)),
                K::Character("w") => Some(Action::Tab(Tab::Watches)),
                K::Character("v") if panel.tab == Tab::Inspect => Some(Action::Watch),
                K::Character(s @ ("1" | "2" | "3" | "4")) if panel.tab != Tab::Inspect => {
                    Some(Action::Metric((s.as_bytes()[0] - b'1') as usize))
                }
                K::Named(Named::Enter) if panel.tab == Tab::Inspect => Some(Action::Follow),
                K::Named(Named::Enter) => Some(Action::Row(panel.cursor())),
                K::Named(Named::ArrowDown) => {
                    panel.move_by(1);
                    None
                }
                K::Named(Named::ArrowUp) => {
                    panel.move_by(-1);
                    None
                }
                K::Named(Named::PageDown) => {
                    panel.move_by(PAGE as isize);
                    None
                }
                K::Named(Named::PageUp) => {
                    panel.move_by(-(PAGE as isize));
                    None
                }
                _ => None,
            },
            _ => None,
        };
        match action {
            Some(Action::Tab(tab)) => {
                panel.tab = tab;
            }
            Some(Action::Containers) => {
                panel.containers = !panel.containers;
                panel.cursor = None;
                panel.expanded = None;
            }
            Some(Action::Metric(i)) => {
                panel.metric = i;
                panel.cursor = None;
            }
            Some(Action::Row(i)) => {
                if let Some(row) = panel.rows.get(i) {
                    panel.cursor = Some(row.id());
                    if row.group() {
                        panel.expanded = (panel.expanded != Some(row.key)).then_some(row.key);
                    } else {
                        let key = row.key;
                        panel.info = Track::at(
                            &self.log,
                            key,
                            panel.source.ms,
                            self.watches.get(key),
                            self.anchor,
                        )
                        .or_else(|| {
                            panel
                                .source
                                .find(key)
                                .map(|p| Track::from(&panel.source, p))
                        });
                        panel.tab = Tab::Inspect;
                    }
                }
            }
            Some(Action::Watch) => {
                if let Some(track) = &panel.info {
                    self.watches.toggle(track);
                }
            }
            Some(Action::Follow) => {
                if let Some(info) = &panel.info {
                    if info.key().1 != 0 {
                        self.select(Some(info.key()));
                        self.marker = None;
                        self.detail = None;
                        self.offset = self
                            .rows_at(self.held())
                            .into_iter()
                            .position(|i| self.log.get(self.held()).tasks[i].key == info.key())
                            .unwrap_or(0);
                        return;
                    }
                }
            }
            None => {
                self.tool = Some(Tool::Processes(panel));
                return;
            }
        }
        if panel.tab != Tab::Inspect {
            panel.rebuild(&self.watches);
        }
        self.tool = Some(Tool::Processes(panel));
    }

    pub(super) fn draw_processes(&self, f: &mut Frame, panel: &Pane) {
        let b = self.processes();
        let x = b.x + 18.;
        let right = b.x + b.width - 18.;
        let y = b.y;
        title(f, x, y + 28., "Process inspector");
        let s = &panel.source;
        let mode = if self.replay.is_some() {
            "Archive"
        } else if panel.frozen {
            "Held"
        } else if self.paused {
            "Paused"
        } else if self.stale() {
            "Stale"
        } else {
            "Live"
        };
        end(
            f,
            drawer::close_rect(b).x - 14.,
            y + 28.,
            format!("{mode}   ·   {}", s.time),
            12.5,
            MUT,
        );
        button(f, drawer::close_rect(b), "Close", false);
        for (i, (tab, caption)) in TABS.iter().enumerate() {
            button(f, tab_rect(b, i, 52.), caption, panel.tab == *tab);
        }
        if panel.tab == Tab::Inspect {
            if let Some(t) = &panel.info {
                self.draw_identity(f, b, s, t);
            } else {
                center(
                    f,
                    b.center_x(),
                    b.center_y() - 12.,
                    "No retained reading for this selection",
                    14.,
                    MUT,
                );
                center(
                    f,
                    b.center_x(),
                    b.center_y() + 14.,
                    "Choose a process in Ranked or Apps.",
                    13.,
                    MUT,
                );
            }
            return;
        }
        for (i, name) in METRICS.iter().enumerate() {
            button(f, tab_rect(b, i, 91.), name, panel.metric == i);
        }
        let start = panel.start();
        let rows = &panel.rows;
        let count = rows.len();
        let heading = match panel.tab {
            Tab::Groups if panel.containers => "Containers",
            Tab::Groups => "Process families",
            Tab::Watches => "Watched processes",
            _ => "Processes",
        };
        let items = rows.iter().filter(|r| !r.indented).count();
        label(f, x, y + 136., format!("{heading}    {items}"), 12., MUT);
        if panel.can_group_containers() {
            button(
                f,
                containers_button(b),
                if panel.containers {
                    "H   Apps"
                } else {
                    "H   Containers"
                },
                false,
            );
        }
        end(f, right - 133., y + 136., "PID", 12., MUT);
        let unit = ["System CPU", "Resident", "Read + write", "Down + up"][panel.metric];
        end(f, right, y + 136., unit, 12., MUT);
        if rows.is_empty() {
            let message = if panel.tab == Tab::Watches {
                "Open a process and press V to add it here."
            } else {
                "No process measurements for this metric."
            };
            center(f, b.center_x(), b.center_y() + 26., message, 14., MUT);
        }
        for (i, row) in rows.iter().skip(start).take(PAGE).enumerate() {
            let rect = row_rect(b, i);
            let cy = rect.center_y();
            let focused = panel.cursor == Some(row.id());
            if focused {
                f.fill(&shape(rect, 6.), c(CY, 0.19));
                f.fill(&shape(r(rect.x + 2., cy - 8., 3., 16.), 1.5), c(CY, 1.));
            }
            let prefix = if row.group() {
                if panel.expanded == Some(row.key) {
                    "−"
                } else {
                    "+"
                }
            } else if row.indented {
                "·"
            } else {
                ""
            };
            label(
                f,
                x + if row.indented { 18. } else { 3. },
                cy,
                prefix,
                14.,
                MUT,
            );
            let state = row.state.unwrap_or("");
            let caption = charts::short(&row.name, if row.state.is_some() { 16 } else { 25 });
            label(
                f,
                x + if row.indented { 32. } else { 20. },
                cy,
                caption,
                13.5,
                WH,
            );
            if row.group() {
                end(f, right - 240., cy, format!("× {}", row.members), 12., MUT);
            }
            if row.state.is_some() {
                end(f, right - 235., cy, state, 12., MUT);
            }
            if !row.container {
                end(f, right - 133., cy, row.key.0, 12., MUT);
            }
            let reading = row.value.map_or_else(
                || "—".into(),
                |v| {
                    format!(
                        "{}{}",
                        if row.partial { "≥ " } else { "" },
                        amount(v, panel.metric, false)
                    )
                },
            );
            end(
                f,
                right,
                cy,
                reading,
                12.,
                if panel.metric == 1 { PU } else { WH },
            );
        }
        let note = if s.archived {
            "Partial process list. Some helpers may be missing."
        } else if panel.metric == 1 {
            "Resident totals can count shared memory more than once."
        } else if panel.metric >= 2 && panel.tab == Tab::Groups {
            "Measured rates only. ≥ means a helper lacks a counter."
        } else if panel.metric >= 2 {
            "Only measured rates are ranked. A dash means unavailable."
        } else if panel.tab == Tab::Groups && panel.containers {
            "Recognized containers only. Enter expands a group."
        } else if panel.tab == Tab::Groups {
            "Groups follow parent identities. Enter expands or inspects."
        } else if panel.tab == Tab::Watches {
            "Watches stay with the same PID and start time for this session."
        } else {
            "CPU is a share of the whole machine."
        };
        label(f, x, b.y + b.height - 49., note, 12., MUT);
        label(
            f,
            x,
            b.y + b.height - 23.,
            "1–4   Metric   ·   Up / Down   Select   ·   Enter   Open",
            12.,
            MUT,
        );
        if count > PAGE {
            end(
                f,
                right,
                b.y + b.height - 23.,
                format!("{} / {}", start / PAGE + 1, count.div_ceil(PAGE)),
                12.,
                WH,
            );
        }
    }

    fn draw_identity(&self, f: &mut Frame, b: Rect, s: &Sample, t: &Track) {
        let (x, y, right) = (b.x + 18., b.y, b.x + b.width - 18.);
        let pid = t.key().0;
        let p = &t.last.task;
        title(f, x, y + 108., charts::short(&p.name, 27));
        end(f, right, y + 108., format!("PID {pid}"), 13., MUT);
        let state = t.state(s);
        let status = if state == "Observed" {
            p.status.to_string()
        } else {
            state.to_string()
        };
        let started = i64::try_from(t.key().1)
            .ok()
            .filter(|t| *t > 0)
            .and_then(|sec| chrono::DateTime::from_timestamp(sec, 0))
            .map(|d| d.format("%Y-%m-%d %H:%M:%S UTC").to_string())
            .unwrap_or_else(|| "unavailable".into());
        label(
            f,
            x,
            y + 134.,
            format!("{status}   ·   Started {started}"),
            12.,
            if state == "Observed" { WH } else { OR },
        );
        let parent = t
            .last
            .parent
            .as_ref()
            .map(|(key, name)| format!("{}   ·   PID {}", charts::short(name, 29), key.0))
            .unwrap_or_else(|| "unavailable".into());
        label(f, x, y + 158., format!("Parent    {parent}"), 12.5, MUT);
        let cols = [right - 224., right - 111., right];
        label(f, x, y + 191., "Recorded readings", 12., MUT);
        for (i, text) in [t.first.time.as_str(), t.last.time.as_str(), "Change"]
            .iter()
            .enumerate()
        {
            end(f, cols[i], y + 191., text, 12., MUT);
        }
        let first = t.first.values();
        let last = t.last.values();
        let names = [
            "System CPU",
            "Resident memory",
            "Disk read",
            "Disk write",
            "Received",
            "Sent",
        ];
        for (i, name) in names.iter().enumerate() {
            let cy = y + 219. + i as f32 * 27.;
            label(f, x, cy, name, 13., WH);
            let delta = first[i]
                .zip(last[i])
                .filter(|_| t.last.ms != t.first.ms)
                .map(|(a, b)| b - a);
            for (j, v) in [first[i], last[i], delta].into_iter().enumerate() {
                let value = v.map_or_else(|| "—".into(), |v| amount(v, i, j == 2));
                end(f, cols[j], cy, value, 12., if j == 1 { WH } else { MUT });
            }
        }
        let note = if t.key().1 == 0 {
            "Unknown start time. Tracking is unavailable.".into()
        } else if t.first.ms == t.last.ms {
            "One reading available. Missing counters are shown as a dash.".into()
        } else {
            format!(
                "First to last observed   ·   {:.1}s{}   ·   CPU change in pp",
                (t.last.ms - t.first.ms) as f64 / 1000.,
                if t.partial { "   ·   Gap" } else { "" }
            )
        };
        label(f, x, y + 384., note, 12., if t.partial { OR } else { MUT });
        label(
            f,
            x,
            y + 407.,
            "Shared memory can count toward several processes.",
            12.,
            MUT,
        );
        if t.key().1 == 0 {
            return;
        }
        let on = self.watches.get(t.key()).is_some();
        let caption = if on {
            "V   Unwatch"
        } else if self.watches.0.len() >= watch::LIMIT {
            "Watchlist full"
        } else {
            "V   Watch"
        };
        button(f, watch_button(b), caption, on);
        center(
            f,
            b.center_x(),
            b.y + b.height - 36.,
            format!("{} / {} watched", self.watches.0.len(), watch::LIMIT),
            12.,
            MUT,
        );
        button(f, follow_button(b), "Enter   Follow in charts", false);
    }
}
