//! Live, resizable dashboard and its window and input state.
mod archive;
mod panels;
use crate::config::{Cli, RuntimeOptions};
use crate::metrics::units::{format_binary_bytes as bytes, format_binary_rate as rate};
use history::{MINUTE, PERIODS};
use iced::{
    alignment::{Horizontal as H, Vertical as V},
    font, keyboard, mouse,
    widget::{
        canvas::{self, Frame, LineCap, Path, Stroke},
        image::Handle,
    },
    window, Color, Element, Font, Length, Point, Rectangle as Rect, Renderer, Size, Subscription,
    Task, Theme,
};
use live::{Key, Sample};
use std::time::{Duration, Instant};
use std::{path::PathBuf, sync::Arc};
#[cfg(test)]
mod benchmark;
mod charts;
mod companion;
mod compare;
#[cfg(any(target_os = "linux", test))]
mod containers;
mod devices;
mod drawer;
mod end;
mod evidence;
mod families;
mod history;
mod inspect;
mod inspector;
mod library;
mod live;
mod machines;
mod navigation;
mod overview;
mod report;
mod settings;
pub(crate) mod summary;
#[cfg(test)]
mod tests;
mod tools;
mod watch;
use history::History;
use inspect::*;
const W: f32 = 1320.;
const HEIGHT: f32 = 790.;
const BACKDROP: u32 = 0x0d0f11;
const GUTTER_OPACITY: f32 = 0.80;
const CY: u32 = 0xff793f;
const PU: u32 = 0x9dbdea;
const GN: u32 = 0x9bdab2;
const OR: u32 = 0xf6c06f;
const WH: u32 = 0xf3f3ef;
const MUT: u32 = 0xadb1b4;
const COLORS: [u32; 3] = [CY, PU, GN];
fn c(rgb: u32, a: f32) -> Color {
    let rgb = settings::ink(rgb);
    Color::from_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, a)
}
fn p(x: f32, y: f32) -> Point {
    Point::new(x, y)
}
fn r(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}
fn shape(b: Rect, k: f32) -> Path {
    Path::rounded_rectangle(b.position(), b.size(), k.into())
}
fn line(f: &mut Frame, a: Point, b: Point, col: u32, opacity: f32, width: f32) {
    f.stroke(
        &Path::line(a, b),
        Stroke::default()
            .with_width(width)
            .with_color(c(col, opacity))
            .with_line_cap(LineCap::Round),
    )
}
#[allow(clippy::too_many_arguments)]
fn text(f: &mut Frame, x: f32, y: f32, s: impl ToString, sz: f32, col: u32, align: H, bold: bool) {
    f.fill_text(canvas::Text {
        content: s.to_string(),
        position: p(x, y),
        size: sz.into(),
        color: c(col, 1.),
        font: Font {
            weight: if bold {
                font::Weight::Semibold
            } else {
                font::Weight::Normal
            },
            ..if sz <= 13. && s.to_string().chars().any(|c| c.is_ascii_digit()) {
                Font::MONOSPACE
            } else if cfg!(target_os = "macos") {
                Font::with_name("Helvetica Neue")
            } else if cfg!(target_os = "windows") {
                Font::with_name("Segoe UI")
            } else {
                Font::DEFAULT
            }
        },
        horizontal_alignment: align,
        vertical_alignment: V::Center,
        ..Default::default()
    })
}
fn label(f: &mut Frame, x: f32, y: f32, s: impl ToString, sz: f32, col: u32) {
    text(f, x, y, s, sz, col, H::Left, false)
}
fn end(f: &mut Frame, x: f32, y: f32, s: impl ToString, sz: f32, col: u32) {
    text(f, x, y, s, sz, col, H::Right, false)
}
fn title(f: &mut Frame, x: f32, y: f32, s: impl ToString) {
    text(f, x, y, s, 16., WH, H::Left, true)
}
fn center(f: &mut Frame, x: f32, y: f32, s: impl ToString, sz: f32, col: u32) {
    text(f, x, y, s, sz, col, H::Center, true)
}
fn panel(f: &mut Frame, b: Rect, _: u32, active: bool) {
    if active {
        f.stroke(
            &shape(b, 6.),
            Stroke::default().with_width(1.6).with_color(c(CY, 1.)),
        )
    }
}
fn button(f: &mut Frame, b: Rect, s: &str, on: bool) {
    f.fill(&shape(b, 6.), c(if on { CY } else { 0x2b2d2e }, 1.));
    center(
        f,
        b.center_x(),
        b.center_y(),
        s,
        13.,
        if on { 0x101011 } else { WH },
    );
}
fn track(f: &mut Frame, b: Rect, v: f32, col: u32) {
    let h = if b.width > 140. { 5. } else { 4. };
    let y = b.center_y() - h / 2.;
    f.fill(&shape(r(b.x, y, b.width, h), h / 2.), c(0x36393c, 1.));
    if v > 0. {
        f.fill(
            &shape(r(b.x, y, (b.width * v / 100.).max(h), h), h / 2.),
            c(col, 1.),
        );
    }
}
fn dial(f: &mut Frame, x: f32, y: f32, rad: f32, value: Option<Load>, name: &str) {
    let col = value.map_or(MUT, |v| v.color);
    let val = value.map_or(0., |v| v.percent.clamp(0., 100.));
    let pos = |v: f32, d: f32| {
        let a = 2.25 + v * 4.925;
        p(x + d * a.cos(), y + d * a.sin())
    };
    for i in 0..=60 {
        let t = i as f32 / 60.;
        let on = val > 0. && t * 100. <= val;
        let len = if i % 5 == 0 { 0.23 } else { 0.16 };
        let path = Path::line(pos(t, rad * (1.1 - len)), pos(t, rad * 1.1));
        f.stroke(
            &path,
            Stroke::default()
                .with_width(if rad > 48. { 2.6 } else { 2. })
                .with_color(c(if on { col } else { 0x494c4e }, 1.)),
        );
    }
    let arc = Path::new(|q| {
        q.move_to(pos(0., rad * 0.795));
        for i in 1..=val.ceil() as u32 {
            q.line_to(pos((i as f32).min(val) / 100., rad * 0.795))
        }
    });
    f.stroke(
        &arc,
        Stroke::default().with_width(1.6).with_color(c(col, 1.)),
    );
    center(
        f,
        x,
        y - 2.,
        value
            .map(|v| format!("{}%", v.percent.round() as u32))
            .unwrap_or_else(|| "—".into()),
        rad * 0.535,
        WH,
    );
    if settings::annotate() && value.is_some() {
        let band = match val.round() as u32 {
            0..=32 => "low",
            33..=66 => "mid",
            _ => "high",
        };
        center(f, x, y + rad * 0.84, format!("{name} · {band}"), 11., col);
    } else {
        center(f, x, y + rad * 0.67, name, 13., col);
    }
}
const MINI: Size = Size::new(438., 412.);
const FULL: Size = Size::new(W, HEIGHT);
const TOP: f32 = 68.;
const GAUGE_W: f32 = 422.;
const BOTTOM: f32 = 570.;
const UPPER_H: f32 = BOTTOM - TOP - 12.;

const SPLIT: f32 = 261.;
const MIN_SPLIT: f32 = 239.;
const MAX_SPLIT: f32 = 301.;
const ROW_H: f32 = 23.4;
const ROW_TOP: f32 = TOP + 81.;
const NAMES: [&str; 3] = ["CPU", "RAM", "GPU"];
#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    Rail,
    Time,
    Card(usize),
    Tile(usize),
}
#[derive(Debug, Clone)]
enum Msg {
    Lan(machines::Event),
    Reading(Arc<Sample>),
    FileDone(Result<library::Completed, String>),
    Resize(Size),
    Wheel(Point, i32),
    Check,
    Tray(crate::desktop::Action),
    Delivered(Option<bool>),
    Animate,
    Recorder,
    Float,
    Down(Point),
    Move(Point),
    Leave,
    Up(Option<Point>),
    Toggle,
    Pause,
    Pin,
    Arrange,
    Reset,
    Key(keyboard::Key),
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Preferences {
    size: [f32; 2],
    split: f32,
    tiles: [usize; 4],
    cards: [usize; 3],
    translucent: bool,
    motion: bool,
    span: u64,
    options: settings::Options,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            // Window content in logical points, independent of the layout's base size.
            size: [1623., 860.],
            split: SPLIT,
            tiles: [0, 1, 2, 3],
            cards: [0, 1, 2],
            translucent: true,
            motion: true,
            span: 900_000,
            options: Default::default(),
        }
    }
}
impl Preferences {
    fn read(path: Option<&PathBuf>) -> Self {
        let mut prefs: Self = path
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        let mut t = prefs.tiles;
        t.sort();
        let mut g = prefs.cards;
        g.sort();
        if t != [0, 1, 2, 3] || g != [0, 1, 2] || !history::WINDOWS.contains(&prefs.span) {
            return Self::default();
        }
        prefs.options.validate();
        prefs.split = prefs.split.clamp(MIN_SPLIT, MAX_SPLIT);
        prefs.size[0] = prefs.size[0].clamp(1024., 7680.);
        prefs.size[1] = prefs.size[1].clamp(630., 4320.);
        prefs
    }
}
struct App {
    lan: machines::Network,
    mini: bool,
    pin: bool,
    paused: bool,
    edit: bool,
    log: History,
    watches: watch::Watchlist,
    library: library::Library,
    replay: Option<library::Replay>,
    anchor: Option<u64>,
    gpu_enabled: bool,
    #[cfg(target_os = "linux")]
    containers: Option<containers::Registry>,
    origin: Instant,
    resume_after: Option<u64>,
    hold: Option<(u64, u64)>,
    marker: Option<(u64, usize)>,
    suppress_hover: bool,
    preview_history: bool,
    detail: Option<usize>,
    recorder: bool,
    floating: bool,
    tween: Option<Instant>,
    motion: bool,
    translucent: bool,
    opacity: f32,
    split: f32,
    drag: Option<Drag>,
    tiles: [usize; 4],
    cards: [usize; 3],
    sort: usize,
    desc: bool,
    selected: Option<Key>,
    ending: end::Ending,
    tool: Option<tools::Tool>,
    filter: Option<String>,
    icon: Handle,
    interval: Duration,
    received: Instant,
    offset: usize,
    thread_offset: usize,
    disk_offset: usize,
    viewport: Size,
    full_size: Size,
    mini_size: Size,
    path: Option<PathBuf>,
    dirty: Option<Instant>,
    options: settings::Options,
    companion: companion::Companion,
    save_failed: bool,
    copied: Option<(Instant, String)>,
    keyboard_row: bool,
    layout_focus: Option<usize>,
    help_more: bool,
}
impl App {
    fn new(runtime: &RuntimeOptions, cli: &Cli) -> Self {
        let path = runtime
            .config_path
            .as_ref()
            .map(|path| path.with_extension("dashboard.json"));
        let prefs = Preferences::read(path.as_ref());
        let mut log = History::new(runtime.refresh_interval.as_millis() as u64);
        log.span = prefs.span;
        log.alerts = runtime.alerts.clone();
        let full_size = Size::new(prefs.size[0], prefs.size[1]);
        Self {
            lan: machines::Network::new(runtime, cli),
            mini: cli.mini,
            pin: false,
            paused: false,
            edit: false,
            log,
            watches: Default::default(),
            library: Default::default(),
            replay: None,
            anchor: None,
            gpu_enabled: runtime.gpu_allowed,
            #[cfg(target_os = "linux")]
            containers: cli.containers.then(containers::Registry::default),
            origin: Instant::now(),
            resume_after: None,
            hold: None,
            marker: None,
            suppress_hover: false,
            preview_history: false,
            detail: None,
            recorder: false,
            floating: false,
            tween: None,
            motion: prefs.motion && !cli.reduce_motion,
            translucent: prefs.translucent && !cli.opaque,
            opacity: cli.opacity.unwrap_or(GUTTER_OPACITY).clamp(0.25, 1.),
            split: prefs.split,
            drag: None,
            tiles: prefs.tiles,
            cards: prefs.cards,
            sort: 1,
            desc: true,
            selected: None,
            ending: end::Ending::new(),
            tool: None,
            filter: None,
            interval: runtime.refresh_interval,
            received: Instant::now(),
            offset: 0,
            thread_offset: 0,
            disk_offset: 0,
            viewport: if cli.mini { MINI } else { full_size },
            full_size,
            mini_size: MINI,
            path,
            dirty: None,
            options: prefs.options,
            companion: companion::Companion::new(),
            save_failed: false,
            copied: None,
            keyboard_row: false,
            layout_focus: None,
            help_more: false,
            // Prefilter the large artwork for a crisp two-scale toolbar icon.
            icon: {
                let image =
                    image::load_from_memory(include_bytes!("../../assets/icons/rt-icon-tahoe.png"))
                        .expect("embedded Tahoe icon")
                        .resize_exact(168, 168, image::imageops::FilterType::Lanczos3)
                        .to_rgba8();
                Handle::from_rgba(168, 168, image.into_raw())
            },
        }
    }
    fn save(&mut self) {
        // Offline launch never writes preferences. In-app replay keeps the
        // live window length and can still save a pending layout change.
        let live = match &self.replay {
            Some(replay) => match &replay.live {
                Some(live) => live,
                None => return,
            },
            None => &self.log,
        };
        if self.dirty.take().is_none() {
            return;
        }
        if let Some(path) = &self.path {
            let prefs = Preferences {
                size: [self.full_size.width, self.full_size.height],
                split: self.split,
                tiles: self.tiles,
                cards: self.cards,
                translucent: self.translucent,
                motion: self.motion,
                span: live.span,
                options: self.options,
            };
            self.save_failed = match prefs.write(path) {
                Ok(()) => false,
                Err(e) => {
                    eprintln!("Could not save dashboard settings: {e}");
                    true
                }
            };
        }
    }
    fn base(&self) -> Size {
        if self.mini {
            MINI
        } else if self.recorder && !self.lan.open {
            EXTENDED
        } else {
            FULL
        }
    }
    fn scale(&self) -> f32 {
        let s = self.base();
        (self.viewport.width / s.width)
            .min(self.viewport.height / s.height)
            .max(0.01)
    }
    fn size(&self) -> Size {
        if self.mini {
            return MINI;
        }
        let z = self.scale();
        Size::new(
            (self.viewport.width / z).max(W),
            (self.viewport.height / z).max(self.base().height),
        )
    }
    fn extra(&self) -> f32 {
        self.size().width - W
    }
    fn right_shift(&self) -> f32 {
        if self.mini {
            0.
        } else {
            self.extra()
        }
    }
    fn extra_y(&self) -> f32 {
        (self.size().height - self.base().height).max(0.)
    }
    fn rail(&self) -> f32 {
        self.split + self.extra() * 0.16
    }
    fn bottom(&self) -> f32 {
        BOTTOM + self.extra_y()
    }
    fn base_y(&self) -> f32 {
        HEIGHT - 16. + self.extra_y()
    }
    fn map_point(&self, q: Point) -> Point {
        let z = self.scale();
        let s = self.size();
        p(
            (q.x - (self.viewport.width - s.width * z) / 2.) / z,
            (q.y - (self.viewport.height - s.height * z) / 2.) / z,
        )
    }
    fn page(&self) -> usize {
        (self.rows_height() / ROW_H).floor() as usize
    }
    fn rows_height(&self) -> f32 {
        let footer = if self.end_target().is_some() {
            end::FOOTER_H
        } else {
            0.
        };
        self.processes().height - 90. - footer
    }
    fn display_rows(&self, at: u64) -> Vec<usize> {
        let mut rows = self.rows_at(at);
        let begin = self.row_start(&rows, at);
        rows.drain(..begin);
        rows.truncate(self.page());
        rows
    }
    fn gauges(&self) -> Rect {
        r(
            self.rail() + 7.,
            TOP,
            GAUGE_W + self.extra() * 0.30,
            UPPER_H,
        )
    }
    fn card(&self, i: usize) -> Rect {
        let stride = (UPPER_H + 8.) / 3.;
        r(
            self.gauges().x,
            TOP + i as f32 * stride,
            GAUGE_W + self.extra() * 0.30,
            stride - 8.,
        )
    }
    fn gauge_plot(b: Rect) -> Rect {
        r(b.x + 155., b.y + 40., b.width - 177., 55.)
    }
    fn network_plot(b: Rect, j: usize) -> Rect {
        let stride = (b.height - 66.) / 2.;
        r(
            b.x + 16.,
            b.y + 64. + j as f32 * stride,
            b.width - 32.,
            stride - 30.,
        )
    }
    fn processes(&self) -> Rect {
        let x = self.gauges().x + (GAUGE_W + self.extra() * 0.30) + 12.;
        r(
            x,
            TOP,
            self.size().width - 16. - x,
            UPPER_H + self.extra_y(),
        )
    }
    fn search(&self) -> Rect {
        r(self.size().width - 16. - 17. - 209., TOP + 11., 209., 30.)
    }
    fn columns(&self) -> [f32; 5] {
        let b = self.processes();
        // Ten monospace digits take about 78 points. Keep a gap even when
        // the CPU divider is at its rightmost position.
        let pid = b.x + b.width * 0.806;
        [
            b.x + 18.,
            b.x + b.width * 0.474,
            (b.x + b.width * 0.67).min(pid - 81.),
            pid,
            b.x + b.width - 18.,
        ]
    }
    fn tile(&self, i: usize) -> Rect {
        let right = self.processes();
        let half = (right.width - 10.) / 2.;
        let h = self.base_y() - self.bottom();
        match i {
            0 => r(16., TOP, self.rail() - 23., self.base_y() - TOP),
            1 => r(right.x, self.bottom(), half, h),
            2 => r(
                self.gauges().x,
                BOTTOM,
                GAUGE_W + self.extra() * 0.30,
                h + self.extra_y(),
            ),
            3 => r(right.x + half + 10., self.bottom(), half, h),
            _ => unreachable!(),
        }
    }
    fn hit(&self, q: Point) -> Option<Drag> {
        if (q.x - self.rail()).abs() < 7. && (TOP..self.base_y()).contains(&q.y) {
            return Some(Drag::Rail);
        }
        for i in 0..3 {
            if self.card(i).contains(q) {
                return Some(Drag::Card(i));
            }
        }
        for i in 0..4 {
            if self.tile(i).contains(q) {
                return Some(Drag::Tile(i));
            }
        }
        None
    }

    fn thread_count(&self) -> usize {
        self.log.data.back().map_or(0, |s| s.threads.len())
    }
    fn thread_rows(&self, b: Rect) -> usize {
        if b.height > 400. && b.y == TOP {
            self.thread_count().clamp(1, 24)
        } else {
            self.thread_count().div_ceil(2).clamp(1, 8)
        }
    }
    fn thread_capacity(&self, b: Rect) -> usize {
        self.thread_rows(b) * if b.y == TOP { 1 } else { 2 }
    }
    fn thread_graphs(&self, b: Rect, j: usize) -> (Rect, Rect) {
        let tall = b.y == TOP;
        let rows = self.thread_rows(b);
        let step = (b.height - 48.) / rows as f32;
        let width = if tall {
            b.width - 32.
        } else {
            (b.width - 48.) / 2.
        };
        let pad = if tall { 29. } else { 21. };
        // Keep even a zero-load trace clear of the bar and its rounded caps.
        let (trace_height, gap) = if tall {
            ((step - 17.).clamp(9., 19.), 5.)
        } else {
            (8., 3.)
        };
        let bar_height = 5.;
        let x = b.x + 16. + (j / rows) as f32 * (width + 16.) + pad;
        let center = b.y + 42. + (j % rows) as f32 * step + step / 2.;
        let y = center - (trace_height + gap + bar_height) / 2.;
        let w = width - pad - 41.;
        (
            r(x, y, w, trace_height),
            r(x, y + trace_height + gap, w, bar_height),
        )
    }
    fn previews_history(&self, q: Point) -> bool {
        !self.mini
            && !self.edit
            && (self.recorder && self.strip().contains(q) || self.probe(q).is_some())
    }
    fn probe(&self, q: Point) -> Option<f32> {
        if self.mini || self.edit {
            return None;
        }
        let index = |b: Rect| b.contains(q).then_some((q.x - b.x) / b.width);
        for i in 0..3 {
            let b = self.card(i);
            if let Some(offset) = index(Self::gauge_plot(b)) {
                return Some(offset);
            }
        }
        if self.detail.is_some() {
            if let Some(n) = index(self.expanded_plot()) {
                return Some(n);
            }
        }
        let threads = self.tile(self.tiles.iter().position(|&i| i == 0)?);
        if threads.contains(q) {
            for j in 0..self.thread_capacity(threads).min(self.thread_count()) {
                if let Some(n) = index(self.thread_graphs(threads, j).0) {
                    return Some(n);
                }
            }
        }
        let b = self.tile(self.tiles.iter().position(|&i| i == 2)?);
        for j in 0..2 {
            if let Some(offset) = index(Self::network_plot(b, j)) {
                return Some(offset);
            }
        }
        None
    }
    fn backdrop_button() -> Rect {
        r(420., 15., 140., 34.)
    }

    fn stale(&self) -> bool {
        self.replay.is_none()
            && !self.paused
            && self.received.elapsed() > self.interval.saturating_mul(3).max(Duration::from_secs(3))
    }
    fn rows_at(&self, at: u64) -> Vec<usize> {
        let s = self.log.get(at);
        let query = self.filter.as_deref().unwrap_or("").to_lowercase();
        let mut rows: Vec<_> = s
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.key.0.to_string().contains(&query)
            })
            .map(|(i, _)| i)
            .collect();
        rows.sort_unstable_by(|&a, &b| {
            let x = &s.tasks[a];
            let y = &s.tasks[b];
            let ord = match self.sort {
                0 => x.name.cmp(&y.name),
                1 => x.cpu.total_cmp(&y.cpu),
                2 => x.memory.cmp(&y.memory),
                _ => x.key.cmp(&y.key),
            };
            (if self.desc { ord.reverse() } else { ord }).then(x.key.cmp(&y.key))
        });
        rows
    }
    fn sampling(&self) -> Subscription<Msg> {
        use iced::futures::{stream, StreamExt};
        if self.replay.is_some() {
            return Subscription::none();
        }
        let (interval, gpu, origin) = (self.interval, self.gpu_enabled, self.origin);
        let buffer = self.log.buffer.clone();
        // Construct the collector only when iced starts a new subscription.
        #[cfg(target_os = "linux")]
        let containers = self.containers.clone();
        let input = stream::once(async move {
            live::stream(
                interval,
                gpu,
                origin,
                buffer,
                #[cfg(target_os = "linux")]
                containers,
            )
        })
        .flatten();
        Subscription::run_with_id(("samples", interval, gpu, origin), input).map(Msg::Reading)
    }
    fn subscription(&self) -> Subscription<Msg> {
        Subscription::batch([
            self.sampling(),
            self.companion.subscription(),
            iced::time::every(Duration::from_secs(1)).map(|_| Msg::Check),
            window::resize_events().map(|(_, size)| Msg::Resize(size)),
            if self.tween.is_some() {
                iced::time::every(Duration::from_millis(33)).map(|_| Msg::Animate)
            } else {
                Subscription::none()
            },
            if self.lan.open {
                iced::event::listen_with(machines::keypress)
            } else {
                keyboard::on_key_press(tools::keypress)
            },
        ])
    }
    fn view(&self) -> Element<'_, Msg> {
        canvas::Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
    fn update(&mut self, msg: Msg) -> Task<Msg> {
        if matches!(
            &msg,
            Msg::Down(_) | Msg::Up(_) | Msg::Key(_) | Msg::Resize(_)
        ) {
            self.dirty = Some(Instant::now());
        }
        if matches!(msg, Msg::Key(_) | Msg::Down(_)) {
            self.copied = None;
        }
        self.cancel_hidden_confirmation(&msg);
        if let Some(task) = self.network_input(&msg) {
            return task;
        }
        if self.log.data.is_empty()
            && !matches!(
                msg,
                Msg::Reading(_)
                    | Msg::Resize(_)
                    | Msg::Check
                    | Msg::Tray(_)
                    | Msg::Delivered(_)
                    | Msg::Lan(_)
            )
        {
            return Task::none();
        }
        if let Some(task) = self.tool_input(&msg) {
            return task;
        }
        match msg {
            Msg::Lan(event) => self.network_event(event),
            Msg::Tray(action) => return self.tray_action(action),
            Msg::Delivered(result) => {
                if let Some(delivered) = result {
                    self.companion.delivery_failed = !delivered;
                }
            }
            Msg::Check => {
                self.refresh_tray();
                if self
                    .dirty
                    .is_some_and(|t| t.elapsed() > Duration::from_millis(400))
                {
                    self.save();
                }
                return self.network_tick();
            }
            Msg::FileDone(result) => self.file_done(result),
            Msg::Reading(sample) => {
                if self.replay.is_some()
                    || self.resume_after.is_some_and(|ms| sample.ms < ms)
                    || self.log.data.back().is_some_and(|s| s.ms >= sample.ms)
                {
                    return Task::none();
                }
                self.received = Instant::now();
                self.network_local(&sample);
                if !self.paused {
                    if !self.log.data.is_empty()
                        && self.motion
                        && self.hold.is_none()
                        && !self.lan.open
                    {
                        self.tween = Some(Instant::now());
                    }
                    let previous = self.log.active;
                    self.log.push(sample, self.selected);
                    let notice = self.new_notice(previous);
                    if let Some(sample) = self.log.data.back() {
                        self.watches.update(sample);
                        if let Some(tool) = &mut self.tool {
                            tool.update_processes(sample, &self.watches);
                        }
                    }
                    self.resume_after = None;
                    if self.anchor.is_some_and(|p| p < self.log.first()) {
                        self.anchor = None;
                    }
                    if self.hold.is_some_and(|v| v.0 < self.log.first()) {
                        self.seek(self.log.first());
                    }
                    if let Some(n) = notice {
                        return self.dispatch(n);
                    }
                }
            }
            Msg::Resize(size) => {
                if size.width > 0. && size.height > 0. {
                    self.viewport = size;
                    if self.mini {
                        self.mini_size = size;
                    } else {
                        self.full_size = size;
                        if self.lan.open {
                            self.lan.clamp(self.size());
                        }
                    }
                }
            }
            Msg::Wheel(q, n) => {
                if !self.mini && !self.edit {
                    if self.processes().contains(q)
                        && self.detail.is_none()
                        && self.drawer().is_none()
                    {
                        let rows = self.rows_at(self.held());
                        let max = rows.len().saturating_sub(self.page());
                        self.offset = self
                            .row_start(&rows, self.held())
                            .saturating_add_signed(n as isize)
                            .min(max);
                        self.keyboard_row = false;
                    } else if let Some(Drag::Tile(slot)) = self.hit(q) {
                        match self.tiles[slot] {
                            0 => {
                                self.thread_offset =
                                    self.thread_offset.saturating_add_signed(n as isize).min(
                                        self.thread_count()
                                            .saturating_sub(self.thread_capacity(self.tile(slot))),
                                    )
                            }
                            3 => {
                                self.disk_offset = self
                                    .disk_offset
                                    .saturating_add_signed(n as isize)
                                    .min(self.log.get(self.held()).disks.len().saturating_sub(3))
                            }
                            _ => {}
                        }
                    }
                }
            }
            Msg::Animate => {
                if self
                    .tween
                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(280))
                {
                    self.tween = None;
                }
            }
            Msg::Recorder => {
                if !self.mini {
                    self.recorder = !self.recorder;
                    self.marker = None;
                    self.edit = false;
                    self.drag = None;
                }
            }
            Msg::Float => {
                if self.mini {
                    return self.update(Msg::Pin);
                }
                self.floating = !self.floating;
                let level = if self.floating {
                    window::Level::AlwaysOnTop
                } else {
                    window::Level::Normal
                };
                let size = self.viewport;
                return window::get_latest().and_then(move |id| {
                    Task::batch([
                        window::toggle_decorations(id),
                        window::change_level(id, level),
                        window::resize(id, size),
                    ])
                });
            }
            Msg::Toggle => {
                self.tool = None;
                let restore_border = self.floating;
                self.floating = false;
                self.mini = !self.mini;
                self.marker = None;
                self.filter = None;
                self.edit = false;
                self.drag = None;
                let size = if self.mini {
                    self.mini_size
                } else {
                    self.full_size
                };
                self.viewport = size;
                let pin = self.mini && self.pin;
                return window::get_latest().and_then(move |id| {
                    Task::batch([
                        if restore_border {
                            window::toggle_decorations(id)
                        } else {
                            Task::none()
                        },
                        window::resize(id, size),
                        window::change_level(
                            id,
                            if pin {
                                window::Level::AlwaysOnTop
                            } else {
                                window::Level::Normal
                            },
                        ),
                    ])
                });
            }
            Msg::Pin => {
                if self.mini {
                    self.pin = !self.pin;
                    let pin = self.pin;
                    return window::get_latest().and_then(move |id| {
                        window::change_level(
                            id,
                            if pin {
                                window::Level::AlwaysOnTop
                            } else {
                                window::Level::Normal
                            },
                        )
                    });
                }
            }
            Msg::Pause if self.replay.is_some() => {
                if self.mini {
                    self.exit_archive()
                } else {
                    self.library_open()
                }
            }
            Msg::Pause => {
                self.companion.cancel();
                self.paused = !self.paused;
                self.log.interrupt();
                self.ending.stage = end::Stage::Idle;
            }
            Msg::Arrange => {
                self.layout_focus = None;
                self.tool = None;
                self.detail = None;
                self.edit = !self.edit;
                self.marker = None;
                self.drag = None;
                self.filter = None
            }
            Msg::Reset => {
                self.layout_focus = None;
                self.split = SPLIT;
                self.tiles = [0, 1, 2, 3];
                self.cards = [0, 1, 2]
            }
            Msg::Down(q) => {
                self.layout_focus = None;
                self.suppress_hover = false;
                self.preview_history = false;
                if self.mini {
                    if q.y < 48. {
                        if q.x > 336. {
                            return self.update(Msg::Toggle);
                        } else if q.x > 242. {
                            return self.update(Msg::Pin);
                        } else if q.x > 151. {
                            return self.update(Msg::Pause);
                        }
                    }
                } else if q.y < 60. {
                    let q = p(q.x - self.right_shift(), q.y);
                    if self.edit && Self::backdrop_button().contains(q) {
                        self.translucent = !self.translucent;
                    }
                    if history_button().contains(q) {
                        return self.update(Msg::Recorder);
                    }
                    if float_button().contains(q) {
                        return self.update(Msg::Float);
                    }
                    if now_button().contains(q) {
                        self.exit_archive();
                    } else if q.x <= 165. && self.floating {
                        return window::get_latest().and_then(window::drag);
                    } else if q.x > 1204. {
                        return self.update(Msg::Toggle);
                    } else if q.x > 1074. {
                        return self.update(Msg::Arrange);
                    } else if q.x > 954. {
                        return self.update(if self.edit { Msg::Reset } else { Msg::Pause });
                    }
                } else if self.recorder && !self.edit && q.y >= HEIGHT + self.extra_y() - 6. {
                    self.recorder_down(q);
                } else if self.edit || self.hit(q) == Some(Drag::Rail) {
                    self.drag = self.hit(q)
                } else if self.probe(q).is_some() {
                    let v = self.snapshot(Some(q));
                    self.seek(v.at);
                    self.hold = Some((v.at, v.end));
                    self.suppress_hover = true;
                } else if let Some(Drag::Card(slot)) = self.hit(q) {
                    self.marker = None;
                    let i = self.cards[slot];
                    self.detail = if self.detail == Some(i) {
                        None
                    } else {
                        Some(i)
                    };
                    self.filter = None;
                } else if let Some(Drag::Tile(slot)) = self.hit(q) {
                    if self.tiles[slot] == 2 {
                        self.marker = None;
                        self.detail = if self.detail == Some(3) {
                            None
                        } else {
                            Some(3)
                        };
                        self.filter = None;
                    }
                } else if let Some(e) = self.drawer() {
                    if let Some(index) = self.drawer_hit(q, e) {
                        if let Some(row) = e.rows.get(index) {
                            self.select((self.selected != Some(row.key)).then_some(row.key));
                        } else if index == 5 {
                            self.marker = None;
                        }
                    }
                } else if self.detail.is_some() {
                    if self
                        .device_button()
                        .is_some_and(|button| button.contains(q))
                    {
                        self.next_device();
                    } else if self.close_tab().contains(q) {
                        self.detail = None;
                    } else if let Some(i) = (0..4).find(|&i| self.tab(i).contains(q)) {
                        self.detail = Some(i);
                    }
                } else if self.processes().contains(q) {
                    let cols = self.columns();
                    if self.end_target().is_some() && self.end_bar().contains(q) {
                        self.end_bar_down(q);
                    } else if self.inspector_button().is_some_and(|b| b.contains(q)) {
                        self.open_processes(inspector::Tab::Inspect);
                    } else if self.search().contains(q) {
                        self.filter.get_or_insert(String::new());
                    } else if (ROW_TOP - 34. ..ROW_TOP).contains(&q.y) && q.x < cols[3] + 16. {
                        let j = if q.x < cols[1] - 76. {
                            0
                        } else if q.x < cols[1] + 16. {
                            1
                        } else if q.x < cols[2] + 16. {
                            2
                        } else {
                            3
                        };
                        self.sort_column(j);
                    } else if q.y >= ROW_TOP {
                        let pid = self
                            .display_rows(self.held())
                            .get(((q.y - ROW_TOP) / ROW_H) as usize)
                            .map(|i| self.log.get(self.held()).tasks[*i].key);
                        if let Some(key) = pid.filter(|_| self.filter.is_some()) {
                            self.accept_filter(key);
                        } else {
                            self.select(if self.selected == pid { None } else { pid });
                        }
                    }
                }
            }
            Msg::Leave => {
                self.preview_history = false;
            }
            Msg::Move(q) => {
                self.suppress_hover = false;
                self.preview_history = self.previews_history(q);
                if self.preview_history && self.ending.stage == end::Stage::Confirm {
                    self.ending.stage = end::Stage::Idle;
                }
                if self.drag == Some(Drag::Time) {
                    let at = self.strip_time(q);
                    if at != self.held() {
                        self.seek(at);
                    }
                }
                if self.drag == Some(Drag::Rail) {
                    self.split = (q.x - self.extra() * 0.16).clamp(MIN_SPLIT, MAX_SPLIT)
                }
            }
            Msg::Up(q) => match (self.drag.take(), q.and_then(|q| self.hit(q))) {
                (Some(Drag::Time), _) => self.suppress_hover = true,
                (Some(Drag::Card(a)), Some(Drag::Card(b))) => self.cards.swap(a, b),
                (Some(Drag::Tile(a)), Some(Drag::Tile(b))) => self.tiles.swap(a, b),
                _ => {}
            },
            Msg::Key(k) if self.navigate(k.as_ref()) => {}
            Msg::Key(keyboard::Key::Named(keyboard::key::Named::F2))
                if !self.mini && !self.edit && self.filter.is_none() =>
            {
                self.copied = Some((Instant::now(), self.log.get(self.held()).time.clone()));
                self.ending.stage = end::Stage::Idle;
                return iced::clipboard::write(self.summary_text());
            }
            Msg::Key(k) => match k.as_ref() {
                keyboard::Key::Named(keyboard::key::Named::Space) if self.filter.is_some() => {
                    if let Some(q) = self.filter.as_mut().filter(|q| q.len() < 18) {
                        q.push(' ');
                    }
                }
                keyboard::Key::Named(keyboard::key::Named::Escape) => {
                    self.drag = None;
                    if self.end_target().is_some() && self.ending.stage == end::Stage::Confirm {
                        self.ending.stage = end::Stage::Idle;
                    } else if self.filter.is_some() {
                        self.filter = None;
                    } else if self.drawer().is_some() {
                        self.marker = None;
                    } else if self.edit {
                        self.edit = false
                    } else if self.detail.is_some() {
                        self.detail = None;
                    } else if self.selected.is_some() {
                        self.select(None);
                    } else if self.hold.is_some() {
                        self.return_live();
                    } else if self.recorder {
                        return self.update(Msg::Recorder);
                    } else if self.floating {
                        return self.update(Msg::Float);
                    }
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowDown) => self.step_change(true),
                keyboard::Key::Named(keyboard::key::Named::ArrowUp) => self.step_change(false),
                keyboard::Key::Named(keyboard::key::Named::ArrowLeft) if self.filter.is_none() => {
                    self.suppress_hover = true;
                    self.seek(self.log.step(self.held(), false))
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowRight) if self.filter.is_none() => {
                    self.suppress_hover = true;
                    if self.log.step(self.held(), true) >= self.log.last() {
                        self.return_live()
                    } else {
                        self.seek(self.log.step(self.held(), true))
                    }
                }
                keyboard::Key::Named(keyboard::key::Named::Delete) if self.filter.is_none() => {
                    self.request_end()
                }
                keyboard::Key::Named(keyboard::key::Named::Enter) => self.confirm_end(),
                keyboard::Key::Named(
                    keyboard::key::Named::Backspace | keyboard::key::Named::Delete,
                ) => {
                    if let Some(s) = &mut self.filter {
                        self.offset = 0;
                        s.pop();
                    }
                }
                keyboard::Key::Named(keyboard::key::Named::Space)
                    if self.filter.is_none() && self.replay.is_none() =>
                {
                    return self.update(Msg::Pause)
                }
                keyboard::Key::Character(s) => {
                    if let Some(q) = &mut self.filter {
                        if q.len() < 18 && s.is_ascii() {
                            self.offset = 0;
                            q.push_str(s)
                        }
                    } else {
                        match s {
                            "r" if !self.mini => return self.update(Msg::Recorder),
                            "f" => return self.update(Msg::Float),
                            "l" => self.exit_archive(),
                            "i" | "g" | "j" | "w" if !self.mini && !self.edit => {
                                self.open_processes(match s {
                                    "g" => inspector::Tab::Groups,
                                    "j" => inspector::Tab::Ranked,
                                    "w" => inspector::Tab::Watches,
                                    _ => inspector::Tab::Inspect,
                                });
                            }
                            "o" if !self.mini && !self.edit => self.library_open(),
                            "b" if !self.mini && !self.edit => self.mark_time(),
                            "d" if !self.mini && !self.edit => self.compare_time(),
                            "t" => self.translucent = !self.translucent,
                            "a" => {
                                self.motion = !self.motion;
                                self.tween = None;
                            }
                            "[" => {
                                self.suppress_hover = true;
                                self.event(false)
                            }
                            "]" => {
                                self.suppress_hover = true;
                                self.event(true)
                            }
                            "1" | "2" | "3" | "4" if !self.mini && !self.edit => {
                                self.marker = None;
                                self.detail = Some((s.as_bytes()[0] - b'1') as usize)
                            }
                            "u" if !self.mini && !self.edit => self.next_device(),
                            "k" => self.request_end(),
                            "m" => return self.update(Msg::Toggle),
                            "p" => return self.update(Msg::Pin),
                            "e" if !self.mini => return self.update(Msg::Arrange),
                            "/" if !self.mini => {
                                self.detail = None;
                                self.edit = false;
                                self.marker = None;
                                self.filter = Some(String::new());
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            },
        }
        Task::none()
    }
}
impl canvas::Program<Msg> for App {
    type State = ();
    fn update(
        &self,
        _: &mut (),
        e: canvas::Event,
        b: Rect,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Msg>) {
        let q = cursor.position_in(b).map(|v| self.map_point(v));
        let msg = match e {
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let y = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => y * 3.,
                    mouse::ScrollDelta::Pixels { y, .. } => y / ROW_H,
                };
                q.filter(|_| y != 0.).map(|pt| {
                    Msg::Wheel(
                        pt,
                        (-y).round() as i32 + if y.abs() < 0.5 { -y.signum() as i32 } else { 0 },
                    )
                })
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                q.map(Msg::Down)
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(Msg::Up(q))
            }
            canvas::Event::Mouse(mouse::Event::CursorLeft) if self.preview_history => {
                Some(Msg::Leave)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. })
                if self.drag.is_some()
                    || self.suppress_hover
                    || q.is_some_and(|pt| self.preview_history != self.previews_history(pt)) =>
            {
                Some(q.map_or(Msg::Leave, Msg::Move))
            }
            _ => None,
        };
        (
            if msg.is_some() {
                canvas::event::Status::Captured
            } else {
                canvas::event::Status::Ignored
            },
            msg,
        )
    }
    fn mouse_interaction(&self, _: &(), bounds: Rect, cursor: mouse::Cursor) -> mouse::Interaction {
        use mouse::Interaction as I;
        let Some(q) = cursor.position_in(bounds) else {
            return I::default();
        };
        let q = self.map_point(q);
        if self.lan.open {
            return self.lan.pointer(q, self.size());
        }
        if self.mini {
            return if q.y < 48. && q.x > 151. {
                I::Pointer
            } else {
                I::default()
            };
        }
        if !self.edit && tools::help_button().contains(p(q.x - self.extra(), q.y)) {
            return I::Pointer;
        }
        if self.inspector_button().is_some_and(|b| b.contains(q)) {
            return I::Pointer;
        }
        if self.tool.is_some() {
            return if self.tool_pointer(q) {
                I::Pointer
            } else {
                I::default()
            };
        }
        if self.drag == Some(Drag::Rail) || self.hit(q) == Some(Drag::Rail) {
            return I::ResizingHorizontally;
        }
        if self.drag.is_some() {
            return I::Grabbing;
        }
        if self.edit && self.hit(q).is_some() {
            return I::Grab;
        }
        if let Some(e) = self.drawer().filter(|_| self.processes().contains(q)) {
            return if self.drawer_hit(q, e).is_some()
                || tools::export_button(self.processes()).contains(q)
            {
                I::Pointer
            } else {
                I::default()
            };
        }
        if self.probe(q).is_some() {
            return I::Crosshair;
        }
        if self.recorder && self.strip().contains(q) {
            return I::Crosshair;
        }
        if !self.edit
            && (matches!(self.hit(q), Some(Drag::Card(_)))
                || matches!(self.hit(q),Some(Drag::Tile(i)) if self.tiles[i]==2))
            || self.recorder && q.y > HEIGHT + self.extra_y()
            || self.device_button().is_some_and(|b| b.contains(q))
            || self.detail.is_some() && self.processes().contains(q) && q.y < TOP + 48.
        {
            return I::Pointer;
        }
        if (self.edit && Self::backdrop_button().contains(p(q.x - self.extra(), q.y)))
            || q.x > 568. + self.extra() && q.y < 60.
            || !self.edit && self.processes().contains(q) && q.y >= ROW_TOP - 34.
        {
            return I::Pointer;
        }
        if !self.edit && self.search().contains(q) {
            return I::Text;
        }
        I::default()
    }
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        b: Rect,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let _palette = self.options.palette.activate();
        let mut f = Frame::new(renderer, b.size());
        let s = self.size();
        let z = self.scale();
        f.translate(iced::Vector::new(
            (b.width - s.width * z) / 2.,
            (b.height - s.height * z) / 2.,
        ));
        f.scale(z);
        // Only the negative space shows the desktop. Keep panel contents opaque.
        let opacity = if self.translucent { self.opacity } else { 1. };
        f.fill_rectangle(Point::ORIGIN, s, c(BACKDROP, opacity));
        if self.translucent {
            // An extra tint behind the toolbar keeps its small labels legible.
            let height = if self.mini { 48. } else { TOP - 8. };
            f.fill_rectangle(Point::ORIGIN, Size::new(s.width, height), c(BACKDROP, 0.55));
        }
        if self.lan.open {
            let hover = cursor.position_in(b).map(|q| self.map_point(q));
            self.lan.draw(&mut f, s, &self.icon, hover);
            return vec![f.into_geometry()];
        }
        if self.log.data.is_empty() {
            center(
                &mut f,
                s.width / 2.,
                s.height / 2.,
                if self.received.elapsed() > Duration::from_secs(8) {
                    "Waiting for system metrics…"
                } else {
                    "Reading system metrics…"
                },
                16.,
                WH,
            );
            return vec![f.into_geometry()];
        }
        let fg = 0x191b1e;
        let edge = 0x343638;
        if self.mini {
            f.fill(&shape(r(12., 54., 414., 224.), 9.), c(fg, 1.));
            f.fill(&shape(r(12., 288., 414., 112.), 9.), c(fg, 1.));
        } else {
            let gauges = self.gauges();
            let processes = self.processes();
            for area in [
                self.tile(0),
                gauges,
                self.tile(2),
                processes,
                r(
                    processes.x,
                    self.bottom(),
                    processes.width,
                    self.base_y() - self.bottom(),
                ),
            ] {
                f.fill(&shape(area, 10.), c(fg, 1.));
            }
            for i in 1..3 {
                let y = self.card(i).y - 4.;
                line(
                    &mut f,
                    p(gauges.x + 16., y),
                    p(gauges.x + gauges.width - 16., y),
                    edge,
                    1.,
                    1.,
                );
            }
            let x = processes.center_x();
            line(
                &mut f,
                p(x, self.bottom() + 16.),
                p(x, self.base_y() - 16.),
                edge,
                1.,
                1.,
            );
        }
        if self.mini {
            self.compact(&mut f)
        } else {
            let hover = cursor.position_in(b).map(|q| self.map_point(q));
            let v = self.snapshot(hover);
            self.top(&mut f, v);
            self.draw_gauges(&mut f, v);
            self.tiles(&mut f, v);
            if let Some(tool) = &self.tool {
                self.draw_tool(&mut f, tool);
            } else if let Some(e) = self.drawer() {
                self.draw_drawer(&mut f, e, hover);
            } else if let Some(i) = self.detail {
                self.details(&mut f, v, i)
            } else {
                self.table(&mut f, v);
            }
            self.draw_layout_focus(&mut f);
            if self.recorder {
                self.recorder_panel(&mut f, v);
            }
            line(
                &mut f,
                p(self.rail(), self.tile(0).center_y() - 17.),
                p(self.rail(), self.tile(0).center_y() + 17.),
                if self.edit { CY } else { 0x4c5055 },
                1.,
                3.,
            );
        }
        vec![f.into_geometry()]
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.save();
    }
}

#[cfg(target_os = "linux")]
fn platform_specific_window_settings() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific {
        application_id: match std::env::var("FLATPAK_ID").as_deref() {
            Ok("io.github.sudoshi.RustTop") => "io.github.sudoshi.RustTop".into(),
            _ => "rust_top".into(),
        },
        ..Default::default()
    }
}

pub fn run(runtime: &RuntimeOptions, cli: &Cli) -> iced::Result {
    let mut app = App::new(runtime, cli);
    if let Some(path) = &cli.replay {
        let recording = archive::Recording::load(path).unwrap_or_else(|err| {
            eprintln!("Could not open recording {}: {err}", path.display());
            std::process::exit(1)
        });
        app.enter_archive(path, recording, true);
    }
    let size = app.viewport;
    iced::application("RustTop", App::update, App::view)
        .subscription(App::subscription)
        .theme(|_| Theme::Dark)
        .style(|_, _| iced::application::Appearance {
            background_color: Color::TRANSPARENT,
            text_color: Color::WHITE,
        })
        .antialiasing(true)
        .window(window::Settings {
            size,
            #[cfg(target_os = "linux")]
            platform_specific: platform_specific_window_settings(),
            resizable: true,
            min_size: Some(MINI),
            transparent: true,
            icon: window::icon::from_file_data(
                include_bytes!("../../assets/icons/rt-icon-tahoe.png"),
                None,
            )
            .ok(),
            ..Default::default()
        })
        .run_with(move || (app, Task::none()))
}
