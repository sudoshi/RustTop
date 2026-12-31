//! Contextual panels replace the process table and own input until dismissed.
use super::*;
use iced::keyboard::{key::Named, Key as K};

pub(super) enum Tool {
    Help(Option<Box<Tool>>),
    Preferences(settings::Pane),
    Library,
    Processes(Box<inspector::Pane>),
    Compare(Box<compare::Pair>),
    Report(Box<report::Preview>),
}

pub(super) fn help_button() -> Rect {
    r(524., 15., 36., 34.)
}

pub(super) fn export_button(b: Rect) -> Rect {
    r(b.x + b.width - 208., b.y + 14., 104., 30.)
}

fn preferences_button(b: Rect) -> Rect {
    r(b.x + b.width - 258., b.y + 14., 148., 30.)
}

fn next_help(b: Rect) -> Rect {
    r(b.x + b.width - 204., b.y + b.height - 41., 186., 30.)
}

fn names_button(b: Rect) -> Rect {
    r(b.x + 18., b.y + b.height - 43., 168., 30.)
}
fn copy_button(b: Rect) -> Rect {
    r(b.center_x() - 52., b.y + b.height - 43., 130., 30.)
}

fn save_button(b: Rect) -> Rect {
    r(b.x + b.width - 156., b.y + b.height - 43., 138., 30.)
}

pub(super) fn keypress(k: K, m: keyboard::Modifiers) -> Option<Msg> {
    if (m.command() && k.as_ref() != K::Character(",")) || m.alt() {
        return None;
    }
    if m.shift() && k.as_ref() == K::Character("/") {
        Some(Msg::Key(K::Character("?".into())))
    } else {
        Some(Msg::Key(k))
    }
}

impl App {
    pub(super) fn data_dir(&self, subdir: &str) -> PathBuf {
        self.path
            .clone()
            .unwrap_or_else(crate::config::default_config_path)
            .with_file_name(subdir)
    }

    pub(super) fn show_tool(&mut self, tool: Tool) {
        self.ending.stage = end::Stage::Idle;
        self.preview_history = false;
        self.suppress_hover = true;
        self.drag = None;
        self.filter = None;
        self.tool = Some(tool);
    }

    fn dismiss_tool(&mut self) {
        if let Some(Tool::Help(previous)) = self.tool.take() {
            self.tool = previous.map(|tool| *tool);
        }
    }

    pub(super) fn preview_report(&mut self) {
        if let Some(e) = self.drawer() {
            let preview = report::Preview::new(e, self.log.get(e.fired_ms));
            self.show_tool(Tool::Report(Box::new(preview)));
        }
    }

    pub(super) fn tool_input(&mut self, msg: &Msg) -> Option<Task<Msg>> {
        let key = match msg {
            Msg::Key(k) => Some(k.as_ref()),
            _ => None,
        };
        let click = |b: Rect| matches!(msg, Msg::Down(q) if b.contains(*q));
        let b = self.processes();
        let help = matches!(key, Some(K::Named(Named::F1) | K::Character("?")))
            && self.filter.is_none()
            || click(r(help_button().x + self.extra(), 15., 36., 34.));
        if help && !self.edit && !self.mini {
            if matches!(self.tool, Some(Tool::Help(_))) {
                self.dismiss_tool();
            } else {
                let previous = self.tool.take().map(Box::new);
                self.help_more = false;
                self.show_tool(Tool::Help(previous));
            }
            return Some(Task::none());
        }
        if matches!(self.tool, Some(Tool::Help(_)))
            && (key == Some(K::Named(Named::Tab)) || click(next_help(b)))
        {
            self.help_more = !self.help_more;
            return Some(Task::none());
        }
        let preferences = (key == Some(K::Character(",")) && self.filter.is_none())
            || (matches!(self.tool, Some(Tool::Help(None))) && click(preferences_button(b)));
        if preferences && !self.edit && !self.mini {
            match self.tool {
                Some(Tool::Preferences(_)) => self.dismiss_tool(),
                Some(Tool::Help(None)) | None => {
                    self.show_tool(Tool::Preferences(Default::default()))
                }
                _ => {}
            }
            return Some(Task::none());
        }
        if self.tool.is_none() {
            if self.drawer().is_some()
                && (key == Some(K::Character("x")) || click(export_button(b)))
            {
                self.preview_report();
                return Some(Task::none());
            }
            return None;
        }
        if !matches!(
            msg,
            Msg::Key(_) | Msg::Down(_) | Msg::Up(_) | Msg::Wheel(_, _) | Msg::Move(_)
        ) {
            return None;
        }
        if key == Some(K::Named(Named::Escape)) || click(drawer::close_rect(b)) {
            self.dismiss_tool();
            return Some(Task::none());
        }
        if matches!(key, Some(K::Character("m" | "e" | "l")))
            || matches!(msg,Msg::Down(pos) if pos.y < 60. && pos.x - self.extra() > 1074.)
        {
            self.tool = None;
            return None;
        }
        if matches!(self.tool, Some(Tool::Preferences(_))) {
            return Some(self.preferences_input(msg));
        }
        if matches!(self.tool, Some(Tool::Processes(_))) {
            self.process_input(msg);
            return Some(Task::none());
        }
        if matches!(self.tool, Some(Tool::Compare(_))) {
            let metric = match (msg, key) {
                (_, Some(K::Character(s @ ("1" | "2" | "3" | "4")))) => {
                    Some((s.as_bytes()[0] - b'1') as usize)
                }
                (Msg::Down(q), _) => self.pair_metric(*q),
                _ => None,
            };
            if let (Some(Tool::Compare(pair)), Some(metric)) = (&mut self.tool, metric) {
                pair.rank(metric);
            }
            return Some(Task::none());
        }
        if matches!(self.tool, Some(Tool::Library)) {
            return Some(self.library_input(msg));
        }
        let dir = self.data_dir("reports");
        if let Some(Tool::Report(preview)) = &mut self.tool {
            if key == Some(K::Character("n")) || click(names_button(b)) {
                preview.toggle_names();
            } else if key == Some(K::Named(Named::Enter)) || click(save_button(b)) {
                preview.save(&dir);
            } else if key == Some(K::Character("c")) || click(copy_button(b)) {
                if let Some(Ok(path)) = &preview.saved {
                    return Some(iced::clipboard::write(path.display().to_string()));
                }
            }
        }
        Some(Task::none())
    }

    pub(super) fn tool_pointer(&self, q: Point) -> bool {
        let b = self.processes();
        if drawer::close_rect(b).contains(q) || (q.y < 60. && q.x - self.extra() > 1074.) {
            return true;
        }
        match &self.tool {
            Some(Tool::Report(preview)) => {
                names_button(b).contains(q)
                    || if matches!(preview.saved, Some(Ok(_))) {
                        copy_button(b).contains(q)
                    } else {
                        save_button(b).contains(q)
                    }
            }
            Some(Tool::Preferences(pane)) => self.preferences_pointer(q, pane),
            Some(Tool::Help(previous)) => {
                next_help(b).contains(q) || previous.is_none() && preferences_button(b).contains(q)
            }
            Some(Tool::Library) => self.library_pointer(q),
            Some(Tool::Processes(pane)) => self.process_pointer(pane, q),
            Some(Tool::Compare(_)) => self.pair_metric(q).is_some(),
            _ => false,
        }
    }

    pub(super) fn draw_tool(&self, f: &mut Frame, tool: &Tool) {
        match tool {
            Tool::Help(_) => self.draw_help(f),
            Tool::Preferences(pane) => self.draw_preferences(f, pane),
            Tool::Library => self.draw_library(f),
            Tool::Processes(pane) => self.draw_processes(f, pane),
            Tool::Compare(pair) => self.draw_pair(f, pair),
            Tool::Report(preview) => self.draw_drawer(f, &preview.visible(), None),
        }
    }

    pub(super) fn report_footer(&self, f: &mut Frame, preview: &report::Preview) {
        let b = self.processes();
        let y = b.y + b.height - 58.;
        let (message, color) = match &preview.saved {
            Some(Ok(path)) => (
                format!(
                    "Saved  ·  {}",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
                GN,
            ),
            Some(Err(err)) => (format!("Save failed  ·  {err}"), OR),
            None => (
                format!("JSON v1  ·  {}", self.data_dir("reports").display()),
                MUT,
            ),
        };
        label(
            f,
            b.x + 18.,
            y,
            charts::short(&message, ((b.width - 42.) / 8.) as usize),
            12.,
            color,
        );
        button(
            f,
            names_button(b),
            if preview.show_names {
                "Names visible   ·   N"
            } else {
                "Names hidden   ·   N"
            },
            preview.show_names,
        );
        if matches!(preview.saved, Some(Ok(_))) {
            button(f, copy_button(b), "C   Copy path", true);
            center(f, save_button(b).center_x(), y + 30., "Saved", 13., GN);
        } else {
            center(f, b.center_x() + 13., y + 30., "PIDs included", 12., MUT);
            button(f, save_button(b), "Enter   Save JSON", true);
        }
    }

    fn draw_help(&self, f: &mut Frame) {
        let b = self.processes();
        title(f, b.x + 18., b.y + 29., "Keyboard shortcuts");
        button(f, drawer::close_rect(b), "Close", false);
        if matches!(self.tool, Some(Tool::Help(None))) {
            button(f, preferences_button(b), ",   Preferences", false);
        }
        let groups: [(&str, &[(&str, &str)]); 2] = if self.help_more {
            [
                (
                    "PROCESS TABLE",
                    &[
                        ("↑  ↓", "Choose a process"),
                        ("PgUp", "Previous page"),
                        ("PgDn", "Next page"),
                        ("Home", "First process"),
                        ("End", "Last process"),
                        ("S", "Next sort column"),
                        ("V", "Reverse order"),
                        ("/", "Filter rows"),
                        ("Enter", "Accept filter result"),
                        ("Esc", "Clear filter or selection"),
                        ("I", "Inspect selection"),
                        ("G · H", "Groups · containers¹"),
                    ],
                ),
                (
                    "LAYOUT AND READINGS",
                    &[
                        ("E", "Arrange or finish"),
                        ("Tab", "Next layout item"),
                        ("←  →", "Move item or divider"),
                        ("Back", "Reset in Arrange"),
                        (",", "Preferences"),
                        ("C", "Palette in Preferences"),
                        ("S", "Save layout there"),
                        ("1 – 3", "Choose a layout slot"),
                        ("Y", "Recorder duration"),
                        ("U", "Next GPU"),
                        ("F2", "Copy reading as text"),
                        ("L", "Live or last sample"),
                    ],
                ),
            ]
        } else {
            [
                (
                    "DASHBOARD",
                    &[
                        ("M", "Mini or full window"),
                        ("P", "Pin Mini"),
                        ("F", "Float window"),
                        ("E", "Arrange panels"),
                        ("T", "Transparency"),
                        ("A", "Gauge motion"),
                        (
                            "1 – 4",
                            if self
                                .log
                                .data
                                .back()
                                .is_some_and(|s| !s.other_gpus.is_empty())
                            {
                                "Details   ·   U next GPU"
                            } else {
                                "Metric details"
                            },
                        ),
                        ("/", "Find name or PID"),
                        ("I / G", "Inspect / app groups"),
                        ("J / W", "Ranked / watchlist"),
                        ("K / Del", "Request end"),
                        ("Enter", "Confirm end"),
                    ],
                ),
                (
                    "FLIGHT RECORDER",
                    &[
                        ("R", "Toggle recorder"),
                        ("O / S", "Files / save in Files"),
                        ("B / D", "Mark A / compare"),
                        ("Space", "Pause or resume"),
                        ("←  →", "Step one sample"),
                        ("[   ]", "Previous / next event"),
                        ("↑  ↓", "Select a change"),
                        ("X", "Preview report"),
                        ("N", "Toggle report names"),
                        ("Enter", "Save in preview"),
                        ("C", "Copy saved path"),
                        ("L", "Latest or exit replay"),
                    ],
                ),
            ]
        };
        for (i, (heading, items)) in groups.into_iter().enumerate() {
            let x = b.x + 18. + (b.width - 16.) / 2. * i as f32;
            label(f, x, b.y + 72., heading, 12., if i == 0 { CY } else { PU });
            for (j, (key, action)) in items.iter().enumerate() {
                let y = b.y + 99. + j as f32 * 29.;
                f.fill(&shape(r(x, y - 12., 66., 24.), 5.), c(0x30343a, 1.));
                center(f, x + 33., y, key, 12., WH);
                label(f, x + 78., y, action, 13., WH);
            }
        }
        line(
            f,
            p(b.x + 18., b.y + b.height - 51.),
            p(b.x + b.width - 18., b.y + b.height - 51.),
            WH,
            0.13,
            1.,
        );
        label(
            f,
            b.x + 18.,
            b.y + b.height - 26.,
            if self.help_more {
                "¹ When container data is available"
            } else if self.replay.is_some() {
                "Esc   Dismiss current view"
            } else {
                "F3   Local network   ·   Esc   Dismiss"
            },
            13.,
            MUT,
        );
        button(
            f,
            next_help(b),
            if self.help_more {
                "Tab   Main shortcuts"
            } else {
                "Tab   More shortcuts"
            },
            false,
        );
    }
}
