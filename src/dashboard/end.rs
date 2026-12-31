//! Ending the selected process: a request, a separate confirmation, then a signal.
use super::*;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System};

/// Windows has no equivalent of a polite termination signal.
const FORCE_ONLY: bool = cfg!(windows);
pub(super) const FOOTER_H: f32 = 46.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Stage {
    Idle,
    Confirm,
    Sent,
    Failed,
    Gone,
}

pub(super) struct Ending {
    pub(super) stage: Stage,
    pub(super) force: bool,
    // Created with the collector so both derive start times from the same boot time.
    sys: System,
}
impl Ending {
    pub(super) fn new() -> Self {
        Self {
            stage: Stage::Idle,
            force: FORCE_ONLY,
            sys: System::new(),
        }
    }
    fn send(&mut self, (pid, started): Key) -> Stage {
        // On Unix, 0 addresses a whole process group and 1 is the init process.
        if pid <= 1 || started == 0 {
            return Stage::Failed;
        }
        let id = Pid::from_u32(pid);
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[id]),
            true,
            ProcessRefreshKind::nothing().without_tasks(),
        );
        // A PID can be reused after the sample was taken. Fail closed on any mismatch.
        let Some(process) = self.sys.process(id).filter(|p| p.start_time() == started) else {
            return Stage::Gone;
        };
        let signal = if self.force {
            Signal::Kill
        } else {
            Signal::Term
        };
        if process.kill_with(signal) == Some(true) {
            Stage::Sent
        } else {
            Stage::Failed
        }
    }
}

impl App {
    pub(super) fn select(&mut self, key: Option<Key>) {
        self.selected = key;
        self.keyboard_row = false;
        self.ending.stage = Stage::Idle;
        self.ending.force = FORCE_ONLY;
    }
    /// The bar must be on screen before a key press or click can act on it.
    pub(super) fn end_target(&self) -> Option<Key> {
        self.selected.filter(|&(pid, started)| {
            pid > 1
                && started != 0
                && self.filter.is_none()
                && self.replay.is_none()
                && self.resume_after.is_none()
                && self.tool.is_none()
                && !self.lan.open
                && !self.mini
                && !self.edit
                && self.detail.is_none()
                && self.hold.is_none()
                && !self.preview_history
                && !self.paused
                && !self.stale()
        })
    }
    // An old confirmation must not come back after a mode change.
    pub(super) fn cancel_hidden_confirmation(&mut self, msg: &Msg) {
        use keyboard::{key::Named, Key as K};
        if self.ending.stage != Stage::Confirm {
            return;
        }
        let moved = match msg {
            Msg::Key(k) => !matches!(
                k.as_ref(),
                K::Named(Named::Enter | Named::Escape | Named::Delete) | K::Character("k")
            ),
            Msg::Down(q) => !self.end_bar().contains(*q),
            Msg::Toggle | Msg::Arrange | Msg::Recorder | Msg::Pause | Msg::Wheel(..) => true,
            _ => false,
        };
        if moved || self.end_target().is_none() {
            self.ending.stage = Stage::Idle;
        }
    }
    fn running(&self, key: Key) -> bool {
        self.ending.stage != Stage::Gone
            && self.log.data.back().is_some_and(|s| s.find(key).is_some())
    }
    pub(super) fn request_end(&mut self) {
        if self.end_target().is_some_and(|k| self.running(k)) {
            if self.ending.stage == Stage::Sent {
                self.ending.force = true;
            }
            self.ending.stage = Stage::Confirm;
        }
    }
    pub(super) fn confirm_end(&mut self) {
        if self.ending.stage != Stage::Confirm {
            return;
        }
        if let Some(key) = self.end_target() {
            self.ending.stage = self.ending.send(key);
        }
    }
    pub(super) fn end_bar(&self) -> Rect {
        let b = self.processes();
        r(
            b.x + 10.,
            b.y + b.height - FOOTER_H - 4.,
            b.width - 20.,
            FOOTER_H,
        )
    }
    /// Cancel takes the place of the first button, so a double-click cannot confirm.
    pub(super) fn cancel_button(&self) -> Rect {
        let b = self.end_bar();
        r(b.x + b.width - 126., b.y + 8., 118., 30.)
    }
    pub(super) fn end_button(&self) -> Rect {
        let b = self.cancel_button();
        if self.ending.stage == Stage::Confirm {
            r(b.x - 126., b.y, b.width, b.height)
        } else {
            b
        }
    }
    pub(super) fn end_bar_down(&mut self, q: Point) {
        let confirming = self.ending.stage == Stage::Confirm;
        if self.end_button().contains(q) {
            if confirming {
                self.confirm_end()
            } else {
                self.request_end()
            }
        } else if confirming && self.cancel_button().contains(q) {
            self.ending.stage = Stage::Idle;
        }
    }
    pub(super) fn draw_end_bar(&self, f: &mut Frame, at: u64) {
        let Some(key) = self.end_target() else {
            return;
        };
        let b = self.end_bar();
        f.fill(&shape(b, 8.), c(0x242629, 1.));
        let name = self
            .log
            .data
            .back()
            .and_then(|s| s.find(key))
            .or_else(|| self.log.get(at).find(key))
            .map_or_else(|| "Process".into(), |p| charts::short(&p.name, 22));
        let running = self.running(key);
        let stage = self.ending.stage;
        let force = self.ending.force;
        let (heading, detail, color) = match stage {
            _ if !running => (name, "No longer running".into(), MUT),
            Stage::Confirm if force => (
                format!("Force quit {name}?"),
                format!("PID {}. Unsaved work will be lost.", key.0),
                OR,
            ),
            Stage::Confirm => (
                format!("End {name}?"),
                format!("PID {}. Unsaved work may be lost.", key.0),
                OR,
            ),
            Stage::Sent => (
                name,
                if force {
                    "Force quit sent. Waiting for it to stop."
                } else {
                    "Asked to close. Waiting for it to stop."
                }
                .into(),
                OR,
            ),
            Stage::Failed => (
                name,
                "Could not end it. It may need admin access.".into(),
                OR,
            ),
            _ => (name, format!("PID {}", key.0), MUT),
        };
        text(f, b.x + 12., b.y + 15., heading, 13.5, WH, H::Left, true);
        // Above 13 points, digits stay in the proportional font and fit the bar.
        label(f, b.x + 12., b.y + 32., detail, 13.1, color);
        if running {
            let confirming = stage == Stage::Confirm;
            if confirming {
                button(f, self.cancel_button(), "Cancel", false);
            }
            let next_force = force || stage == Stage::Sent;
            button(
                f,
                self.end_button(),
                if next_force {
                    "Force quit"
                } else {
                    "End process"
                },
                confirming,
            );
        }
    }
}
