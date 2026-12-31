use super::*;
use history::WINDOWS;
pub(super) const EXTENDED: Size = Size::new(W, 910.);
pub(super) const RED: u32 = 0xff7067;
pub(super) const AQUA: u32 = 0x67cec5;
pub(super) const DIM: u32 = 0x80868c;
pub(super) const LABELS: [&str; 4] = ["CPU", "RAM", "GPU", "Network"];
const DURATION: [&str; 3] = ["5 min", "15 min", "1 hour"];
#[derive(Clone, Copy)]
pub(super) struct View {
    pub at: u64,
    pub end: u64,
    pub focus: Option<Key>,
    pub probing: bool,
}
pub(super) fn pressure_color(col: u32, pressure: f32) -> u32 {
    if pressure < 85. {
        blend(col, OR, (pressure - 73.) / 12.)
    } else {
        blend(OR, RED, (pressure - 85.) / 9.)
    }
}
fn blend(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (settings::ink(a), settings::ink(b));
    let channel = |i: u32| {
        let x = ((a >> i) & 255) as f32;
        let y = ((b >> i) & 255) as f32;
        ((x + (y - x) * t.clamp(0., 1.)).round() as u32) << i
    };
    channel(16) | channel(8) | channel(0)
}
// Blend over time between fixed bands. A jump across both boundaries
// passes through yellow in either direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Load {
    pub percent: f32,
    pub color: u32,
}
impl Load {
    fn band(percent: f32) -> f32 {
        match percent.round() as u32 {
            0..=32 => 0.,
            33..=66 => 1.,
            _ => 2.,
        }
    }
    pub fn between(from: f32, to: f32, progress: f32) -> Self {
        const GREEN: u32 = 0x53dc8e;
        const YELLOW: u32 = 0xffdc51;
        let interpolate = |a: f32, b: f32| a + (b - a) * progress;
        let band = interpolate(Self::band(from), Self::band(to));
        Self {
            percent: interpolate(from, to),
            color: if band <= 1. {
                blend(GREEN, YELLOW, band)
            } else {
                blend(YELLOW, RED, band - 1.)
            },
        }
    }
}
pub(super) fn history_button() -> Rect {
    r(568., 15., 124., 34.)
}
pub(super) fn float_button() -> Rect {
    r(700., 15., 98., 34.)
}
pub(super) fn now_button() -> Rect {
    r(806., 15., 144., 34.)
}
fn range_button(i: usize) -> Rect {
    r(208. + i as f32 * 70., 798., 64., 28.)
}
fn files_button() -> Rect {
    r(422., 798., 60., 28.)
}
fn mark_button() -> Rect {
    r(488., 798., 72., 28.)
}
fn compare_button() -> Rect {
    r(566., 798., 84., 28.)
}
fn previous() -> Rect {
    r(982., 798., 102., 28.)
}
fn next() -> Rect {
    r(1090., 798., 94., 28.)
}
fn live() -> Rect {
    r(1190., 798., 96., 28.)
}
pub(super) fn glow(f: &mut Frame, b: Rect, col: u32) {
    for (width, alpha) in [(10., 0.035), (6., 0.065), (2., 0.4)] {
        f.stroke(
            &shape(b, 8.),
            Stroke::default()
                .with_width(width)
                .with_color(c(col, alpha)),
        );
    }
}

impl App {
    pub(super) fn held(&self) -> u64 {
        self.hold
            .map(|v| v.0.max(self.log.first()))
            .unwrap_or(self.log.last())
    }
    pub(super) fn seek(&mut self, t: u64) {
        if self.log.data.is_empty() {
            return;
        }
        self.marker = None;
        self.ending.stage = end::Stage::Idle;
        let at = self.log.get(t).ms;
        self.hold = Some((at, (at + 20_000).min(self.log.last())));
    }
    pub(super) fn drawer(&self) -> Option<&evidence::Evidence> {
        self.log.evidence.get(&self.marker?)
    }
    pub(super) fn return_live(&mut self) {
        self.hold = None;
        self.preview_history = false;
        self.marker = None;
        self.suppress_hover = true;
        self.ending.stage = end::Stage::Idle;
    }
    fn open_event(&mut self, key: (u64, usize)) {
        let adapters = self.log.event_adapters(key.0, key.1);
        if adapters != 0 {
            self.log
                .switch_device(key.0, adapters.trailing_zeros() as usize);
        }
        self.seek(key.0);
        self.marker = Some(key);
        self.recorder = true;
        self.detail = None;
        self.filter = None;
        self.suppress_hover = true;
    }
    pub(super) fn event(&mut self, next: bool) {
        if self.mini || self.edit {
            return;
        }
        let at = self.held();
        // Use the metric as a tie-breaker so simultaneous CPU/RAM spikes
        // are individually reachable even when drawn at the same pixel.
        let found = if next {
            let after = self.marker.unwrap_or((at, usize::MAX));
            self.log.events.iter().find(|&&key| key > after)
        } else {
            let before = self
                .marker
                .unwrap_or((at, if self.hold.is_some() { 0 } else { usize::MAX }));
            self.log.events.iter().rev().find(|&&key| key < before)
        };
        if let Some(&key) = found {
            self.open_event(key);
        } else if next {
            self.return_live()
        }
    }
    pub(super) fn step_change(&mut self, down: bool) {
        let Some(e) = self.drawer() else { return };
        let n = e.rows.len();
        if n == 0 {
            return;
        }
        let selected = e.rows.iter().position(|row| Some(row.key) == self.selected);
        let i = match (selected, down) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        self.select(Some(e.rows[i].key));
    }
    pub(super) fn strip(&self) -> Rect {
        r(36., 839. + self.extra_y(), self.size().width - 72., 47.)
    }
    pub(super) fn strip_time(&self, q: Point) -> u64 {
        let b = self.strip();
        let span = self.log.last() - self.log.first();
        let at =
            self.log.first() + (((q.x - b.x) / b.width).clamp(0., 1.) * span as f32).round() as u64;
        self.log
            .events
            .iter()
            .map(|v| v.0)
            .min_by_key(|ms| ms.abs_diff(at))
            .filter(|ms| ms.abs_diff(at) as f32 * b.width <= 4. * span as f32)
            .unwrap_or(at)
    }
    pub(super) fn recorder_down(&mut self, q: Point) {
        let btn = p(q.x, q.y - self.extra_y());
        let far = p(btn.x - self.extra(), btn.y);
        if self.strip().contains(q) {
            self.drag = Some(Drag::Time);
            let ms = self.strip_time(q);
            let mut matching = self.log.events.iter().copied().filter(|k| k.0 == ms);
            let first = matching.next();
            let key = self
                .marker
                .filter(|m| m.0 == ms)
                .and_then(|m| matching.find(|&k| k > m))
                .or(first);
            if let Some(k) = key {
                self.open_event(k);
            } else {
                self.seek(ms);
            }
        } else if files_button().contains(btn) {
            self.library_open()
        } else if mark_button().contains(btn) {
            self.mark_time()
        } else if compare_button().contains(btn) {
            self.compare_time()
        } else if previous().contains(far) {
            self.event(false)
        } else if next().contains(far) {
            self.event(true)
        } else if live().contains(far) {
            self.exit_archive()
        } else if let Some(j) =
            (0..3).find(|&j| self.replay.is_none() && range_button(j).contains(btn))
        {
            self.recorder_range(j);
        }
    }
    pub(super) fn recorder_range(&mut self, j: usize) {
        if self.replay.is_none() && j < WINDOWS.len() {
            self.log.span = WINDOWS[j];
            self.log.trim();
            self.anchor = self.anchor.filter(|at| *at >= self.log.first());
            if self.hold.is_some_and(|h| h.0 < self.log.first()) {
                self.seek(self.log.first())
            }
        }
    }
    pub(super) fn snapshot(&self, q: Option<Point>) -> View {
        let mut at = self.held();
        let mut end = self.hold.map(|v| v.1.max(at)).unwrap_or(at);
        let mut focus = self.selected.filter(|_| self.tool.is_none());
        let mut probing = self.hold.is_some();
        if let Some(q) = q.filter(|_| {
            self.tool.is_none()
                && !self.mini
                && !self.edit
                && !self.suppress_hover
                && self.drag.is_none()
        }) {
            if self.recorder && self.strip().contains(q) {
                at = self.log.get(self.strip_time(q)).ms;
                end = (at + 20_000).min(self.log.last());
                probing = true;
            } else if let Some(frac) = self.probe(q) {
                let ms = end.saturating_sub(((1. - frac) * MINUTE as f32) as u64);
                if ms >= self.log.first() && ms - self.log.get(ms).ms <= self.log.max_gap {
                    at = self.log.get(ms).ms;
                    probing = true;
                }
            } else if focus.is_none()
                && self.detail.is_none()
                && self.drawer().is_none()
                && self.processes().contains(q)
                && q.y >= ROW_TOP
            {
                focus = self
                    .display_rows(at)
                    .get(((q.y - ROW_TOP) / ROW_H) as usize)
                    .map(|&i| self.log.get(at).tasks[i].key);
            }
        }
        View {
            at,
            end,
            focus,
            probing,
        }
    }
    pub(super) fn recorder_panel(&self, f: &mut Frame, v: View) {
        let extra = self.extra();
        let y = self.extra_y();
        let shifted = |b: Rect| r(b.x + extra, b.y + y, b.width, b.height);
        f.fill(
            &shape(r(16., 786. + y, 1288. + extra, 108.), 10.),
            c(0x191b1e, 1.),
        );
        title(f, 34., 812. + y, "Flight recorder");
        if let Some(replay) = &self.replay {
            label(f, 202., 812. + y, charts::short(&replay.name, 24), 12., PU);
        } else {
            for j in 0..3 {
                let b = range_button(j);
                button(
                    f,
                    r(b.x, b.y + y, b.width, b.height),
                    DURATION[j],
                    self.log.span == WINDOWS[j],
                )
            }
        }
        for (b, caption, active) in [
            (
                files_button(),
                "Files",
                matches!(self.tool, Some(tools::Tool::Library)),
            ),
            (mark_button(), "Mark A", self.anchor.is_some()),
            (
                compare_button(),
                "Compare",
                matches!(self.tool, Some(tools::Tool::Compare(_))),
            ),
        ] {
            button(f, r(b.x, b.y + y, b.width, b.height), caption, active);
        }
        let b = self.strip();
        let start = self.log.first();
        let span = (self.log.last() - start).max(1);
        let x = |at: u64| b.x + b.width * (at - start) as f32 / span as f32;
        let mut msg = format!("{} events  ·  {}s", self.log.events.len(), span / 1000);
        let mut color = MUT;
        let mut described = false;
        for &(ms, i) in &self.log.events {
            let col = [CY, PU, GN, RED, AQUA][i];
            line(
                f,
                p(x(ms), b.y + 6.),
                p(x(ms), b.y + b.height),
                col,
                0.24,
                1.,
            );
            f.fill(&Path::circle(p(x(ms), b.y + 3.), 2.5), c(col, 1.));
            if !described && v.at == ms && self.marker.is_none_or(|m| m.0 != ms || m.1 == i) {
                described = true;
                msg = if let Some(e) = self.log.evidence.get(&(ms, i)) {
                    format!(
                        "{}  ·  {:.0}%  {}",
                        history::LABELS[i],
                        e.value,
                        if self.marker == Some((ms, i)) {
                            "Esc"
                        } else {
                            "›"
                        }
                    )
                } else {
                    let mask = self.log.event_adapters(ms, i);
                    if mask != 0 && !self.log.get(ms).other_gpus.is_empty() {
                        let first = mask.trailing_zeros() + 1;
                        let more = mask.count_ones() - 1;
                        let extra = if more > 0 {
                            format!(" +{more}")
                        } else {
                            String::new()
                        };
                        format!("{}  ·  GPU {first}{extra}", history::LABELS[i])
                    } else {
                        history::LABELS[i].into()
                    }
                };
                color = col;
            }
        }
        if let Some(at) = self.anchor {
            line(f, p(x(at), b.y), p(x(at), b.y + b.height), PU, 1., 2.);
            if !described {
                msg = format!("A  ·  {}", self.log.get(at).time);
                color = PU;
            }
        }
        label(
            f,
            661.,
            812. + y,
            charts::short(&msg, ((175. + extra) / 7.8) as usize),
            12.,
            color,
        );
        end(
            f,
            961. + extra,
            812. + y,
            self.log.get(v.at).time.as_str(),
            13.,
            WH,
        );
        button(f, shifted(previous()), "‹  Previous", false);
        button(f, shifted(next()), "Next  ›", false);
        button(
            f,
            shifted(live()),
            if let Some(replay) = &self.replay {
                if replay.live.is_some() {
                    "Exit replay"
                } else {
                    "Latest"
                }
            } else if self.paused {
                "Latest"
            } else {
                "Live"
            },
            !v.probing,
        );
        let chart = r(b.x, b.y + 9., b.width, b.height - 10.);
        for i in [1, 2, 0] {
            let path = Path::new(|line| {
                self.log
                    .overview
                    .trace(i, self.log.max_gap, |ms, value, join| {
                        let point = p(
                            x(ms),
                            chart.y + chart.height * (1. - value.clamp(0., 100.) / 100.),
                        );
                        if join {
                            line.line_to(point);
                        } else {
                            line.move_to(point);
                        }
                    })
            });
            f.stroke(
                &path,
                Stroke::default()
                    .with_width(1.15)
                    .with_color(c(COLORS[i], 0.76)),
            );
        }
        line(f, p(x(v.at), b.y), p(x(v.at), b.y + b.height), WH, 1., 1.5);
        f.fill(&Path::circle(p(x(v.at), b.y + 3.), 3.5), c(WH, 1.));
    }
    pub(super) fn tab(&self, i: usize) -> Rect {
        let b = self.processes();
        r(b.x + 16. + i as f32 * 95., b.y + 14., 89., 30.)
    }
    pub(super) fn close_tab(&self) -> Rect {
        r(self.size().width - 112., TOP + 14., 80., 30.)
    }
    pub(super) fn expanded_plot(&self) -> Rect {
        let b = self.processes();
        r(b.x + 20., b.y + 111., b.width - 40., 105.)
    }
}
