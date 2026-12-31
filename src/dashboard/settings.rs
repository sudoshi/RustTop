//! Contextual preferences. The default palette is a pass-through so the
//! original surfaces, gauge bands and typography stay exactly as drawn.
use super::*;
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Palette {
    #[default]
    Original,
    Contrast,
    BlueGold,
}

thread_local! {
    static CURRENT: Cell<Palette> = const { Cell::new(Palette::Original) };
}

pub(super) struct Restore(Palette);
impl Drop for Restore {
    fn drop(&mut self) {
        CURRENT.set(self.0);
    }
}

impl Palette {
    // Scope palette changes to one draw call, including its early returns.
    pub fn activate(self) -> Restore {
        Restore(CURRENT.replace(self))
    }
}

pub(super) fn annotate() -> bool {
    CURRENT.get() != Palette::Original
}

pub(super) fn ink(rgb: u32) -> u32 {
    match (CURRENT.get(), rgb) {
        (Palette::Contrast, WH) => 0xffffff,
        (Palette::Contrast, MUT | DIM) => 0xd5dadd,
        (Palette::Contrast, BACKDROP | 0x191b1e) => 0x080a0c,
        (Palette::Contrast, 0x343638 | 0x494c4e | 0x36393c) => 0x727980,
        (Palette::BlueGold, GN | 0x53dc8e) => 0x76c9f6,
        (Palette::BlueGold, OR | 0xffdc51) => 0xffdf88,
        (Palette::BlueGold, RED) => 0xf0a6d4,
        _ => rgb,
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Layout {
    split: f32,
    tiles: [usize; 4],
    cards: [usize; 3],
}

impl Layout {
    fn valid(&self) -> bool {
        let mut tiles = self.tiles;
        let mut cards = self.cards;
        tiles.sort_unstable();
        cards.sort_unstable();
        tiles == [0, 1, 2, 3] && cards == [0, 1, 2]
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Options {
    pub palette: Palette,
    pub notifications: Option<bool>,
    pub tray: bool,
    layouts: [Option<Layout>; 3],
}

impl Options {
    pub fn validate(&mut self) {
        for entry in &mut self.layouts {
            *entry = entry.filter(Layout::valid);
            if let Some(layout) = entry {
                layout.split = layout.split.clamp(MIN_SPLIT, MAX_SPLIT);
            }
        }
    }
}

impl Preferences {
    pub(super) fn write(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let path = std::path::absolute(path)?;
        let mut file =
            tempfile::NamedTempFile::new_in(path.parent().unwrap_or(std::path::Path::new(".")))?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Pane {
    saving: bool,
    message: Option<String>,
}

const PALETTES: [Palette; 3] = [Palette::Original, Palette::Contrast, Palette::BlueGold];
const LABELS: [&str; 3] = ["Original", "High contrast", "Blue and gold"];

#[derive(Clone, Copy)]
enum Choice {
    Color(usize),
    Motion,
    Glass,
    Notify,
    Snooze,
    Tray,
    Lan,
    Save,
    Slot(usize),
}

impl Choice {
    fn rect(self, b: Rect) -> Rect {
        let left = b.x + 18.;
        let width = b.width - 36.;
        let right = left + width;
        let third = (width - 16.) / 3.;
        let half = (width - 8.) / 2.;
        match self {
            Self::Color(i) => r(left + i as f32 * (third + 8.), b.y + 83., third, 31.),
            Self::Motion => r(left, b.y + 124., half, 31.),
            Self::Glass => r(left + half + 8., b.y + 124., half, 31.),
            Self::Notify => r(left, b.y + 211., half, 31.),
            Self::Snooze => r(left + half + 8., b.y + 211., half, 31.),
            Self::Tray => r(left, b.y + 252., half, 31.),
            Self::Lan => r(left + half + 8., b.y + 252., half, 31.),
            Self::Save => r(right - 155., b.y + 322., 155., 30.),
            Self::Slot(i) => r(left + i as f32 * (third + 8.), b.y + 363., third, 31.),
        }
    }

    fn hit(b: Rect, q: Point) -> Option<Self> {
        [
            Self::Motion,
            Self::Glass,
            Self::Notify,
            Self::Snooze,
            Self::Tray,
            Self::Lan,
            Self::Save,
        ]
        .into_iter()
        .chain((0..3).map(Self::Color))
        .chain((0..3).map(Self::Slot))
        .find(|c| c.rect(b).contains(q))
    }
}

impl App {
    fn allowed(&self, choice: Choice, pane: &Pane) -> bool {
        match choice {
            Choice::Notify => self.replay.is_none() && self.log.alerts.enabled,
            Choice::Snooze => self.notifying(),
            Choice::Tray | Choice::Save => !self.offline(),
            Choice::Lan => self.replay.is_none(),
            Choice::Slot(i) => pane.saving || self.options.layouts[i].is_some(),
            _ => true,
        }
    }

    pub(super) fn preferences_pointer(&self, q: Point, pane: &Pane) -> bool {
        Choice::hit(self.processes(), q).is_some_and(|c| self.allowed(c, pane))
    }

    pub(super) fn preferences_input(&mut self, msg: &Msg) -> Task<Msg> {
        use Choice::*;
        let Some(tools::Tool::Preferences(pane)) = &self.tool else {
            return Task::none();
        };
        let choice = match msg {
            Msg::Down(q) => Choice::hit(self.processes(), *q),
            Msg::Key(keyboard::Key::Character(c)) => match c.as_str() {
                "c" => Some(Color((self.options.palette as usize + 1) % PALETTES.len())),
                "a" => Some(Motion),
                "t" => Some(Glass),
                "n" => Some(Notify),
                "z" => Some(Snooze),
                "p" => Some(Tray),
                "s" => Some(Save),
                "1" | "2" | "3" => Some(Slot((c.as_bytes()[0] - b'1') as usize)),
                _ => None,
            },
            _ => None,
        };
        let Some(choice) = choice.filter(|&c| self.allowed(c, pane)) else {
            return Task::none();
        };
        let saving = pane.saving;
        let mut feedback = None;
        match choice {
            Color(i) => self.options.palette = PALETTES[i],
            Motion => {
                self.motion = !self.motion;
                self.tween = None;
            }
            Glass => self.translucent = !self.translucent,
            Notify => {
                let on = !self.notifying();
                self.options.notifications =
                    (on != self.log.alerts.desktop_notifications).then_some(on);
                self.companion.snooze = None;
                self.companion.delivery_failed = false;
                self.companion.cancel();
            }
            Snooze => self.toggle_snooze(),
            Tray => self.options.tray = !self.options.tray,
            Lan => return self.open_network(true),
            Save => (),
            Slot(i) if saving => {
                self.options.layouts[i] = Some(Layout {
                    split: self.split,
                    tiles: self.tiles,
                    cards: self.cards,
                });
                feedback = Some(format!("Stored current arrangement in layout {}", i + 1));
            }
            Slot(i) => {
                if let Some(layout) = self.options.layouts[i] {
                    self.split = layout.split;
                    self.tiles = layout.tiles;
                    self.cards = layout.cards;
                    feedback = Some(format!("Applied layout {}", i + 1));
                }
            }
        }
        if let Some(tools::Tool::Preferences(pane)) = &mut self.tool {
            pane.saving = matches!(choice, Save) && !saving;
            pane.message = feedback;
        }
        self.refresh_tray();
        self.save();
        Task::none()
    }

    pub(super) fn draw_preferences(&self, f: &mut Frame, pane: &Pane) {
        use Choice::*;
        let b = self.processes();
        let x = b.x + 18.;
        let y = b.y;
        title(f, x, y + 29., "Preferences");
        button(f, drawer::close_rect(b), "Close", false);
        let mut control = |choice: Choice, name: &str, selected: bool| {
            let area = choice.rect(b);
            if self.allowed(choice, pane) {
                button(f, area, name, selected);
            } else {
                center(f, area.center_x(), area.center_y(), name, 13., MUT);
            }
        };
        for (i, name) in LABELS.iter().enumerate() {
            control(Color(i), name, self.options.palette == PALETTES[i]);
        }
        control(
            Motion,
            if self.motion {
                "A   Motion on"
            } else {
                "A   Motion off"
            },
            false,
        );
        control(
            Glass,
            if self.translucent {
                "T   Translucent"
            } else {
                "T   Opaque"
            },
            false,
        );
        control(
            Notify,
            if self.replay.is_some() {
                "Offline in replay"
            } else if !self.log.alerts.enabled {
                "Alerts disabled in config"
            } else if self.notifying() {
                "N   Notifications on"
            } else {
                "N   Notifications off"
            },
            false,
        );
        let snooze = self
            .companion
            .snooze
            .and_then(|t| t.checked_duration_since(Instant::now()));
        control(
            Snooze,
            if self.companion.muted() && self.notifying() {
                "Z   Resume notifications"
            } else {
                "Z   Snooze for 15 min"
            },
            false,
        );
        control(
            Tray,
            if self.offline() {
                "Tray disabled in replay"
            } else if self.options.tray {
                "P   Menu bar or tray on"
            } else {
                "P   Menu bar or tray off"
            },
            false,
        );
        control(
            Lan,
            if self.replay.is_some() {
                "LAN disabled in replay"
            } else if self.lan.running {
                "F3   LAN sharing on"
            } else {
                "F3   LAN monitoring"
            },
            false,
        );
        control(
            Save,
            if pane.saving {
                "S   Cancel"
            } else {
                "S   Save layout"
            },
            pane.saving,
        );
        for (i, layout) in self.options.layouts.iter().enumerate() {
            let name = match (layout, pane.saving) {
                (None, false) => "Empty",
                (None, true) => "Store",
                (Some(_), true) => "Replace",
                (Some(_), false) => "Apply",
            };
            control(Slot(i), &format!("{}   {name}", i + 1), false);
        }
        label(
            f,
            x,
            y + 64.,
            format!(
                "APPEARANCE    ·    C   {}",
                LABELS[self.options.palette as usize]
            ),
            12.,
            MUT,
        );
        label(
            f,
            x,
            y + 190.,
            "DESKTOP    ·    Sustained CPU and memory alerts",
            12.,
            MUT,
        );
        let (status, color) = if self.companion.tray_failed {
            ("Tray unavailable".into(), OR)
        } else if self.companion.delivery_failed && self.notifying() {
            ("Notification delivery failed".into(), OR)
        } else if let Some(d) = snooze.filter(|_| self.notifying()) {
            (
                format!("Snoozed   ·   {} min left", d.as_secs().div_ceil(60)),
                PU,
            )
        } else {
            (
                if self.lan.running {
                    "Check LAN settings before quitting to manage background sharing."
                } else {
                    "Close window to quit"
                }
                .into(),
                MUT,
            )
        };
        label(f, x, y + 300., status, 13., color);
        label(f, x, y + 337., "SAVED LAYOUTS", 12., MUT);
        label(
            f,
            x,
            y + 416.,
            if pane.saving {
                "Choose a slot to store the current panel order and rail width."
            } else {
                pane.message
                    .as_deref()
                    .unwrap_or("Use 1, 2 or 3 to apply a layout. Press S first to store it.")
            },
            13.,
            WH,
        );
        let footer = y + b.height - 51.;
        line(
            f,
            p(x, footer),
            p(b.x + b.width - 18., footer),
            WH,
            0.13,
            1.,
        );
        let (message, col) = if self.save_failed {
            ("Could not save preferences", OR)
        } else if self.offline() || self.path.is_none() {
            ("Changes apply to this session only", MUT)
        } else {
            ("Changes save automatically", MUT)
        };
        label(f, x, footer + 25., message, 13., col);
        end(
            f,
            b.x + b.width - 18.,
            footer + 25.,
            "Esc   Close",
            13.,
            MUT,
        );
    }
}
