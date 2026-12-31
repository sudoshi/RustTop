//! Keep OS integration opt-in. The live rule tracker owns episode timing.
//! The menu never replaces the normal window or intercepts the close button.
use super::*;
use crate::desktop::{Action, Notice, Tray};

#[derive(Default)]
pub(super) struct Companion {
    pub tray: Option<Tray>,
    wayland: bool,
    pub tray_failed: bool,
    pub delivery_failed: bool,
    pub snooze: Option<Instant>,
    // Invalidate work which has not yet reached the OS, e.g. on entering replay.
    generation: Arc<()>,
}

impl Companion {
    pub fn new() -> Self {
        // Match winit's backend choice before the event loop consumes WAYLAND_SOCKET.
        // A Wayland client can minimize but cannot restore or focus its own window.
        Self {
            wayland: cfg!(target_os = "linux")
                && ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
                    .iter()
                    .any(|key| std::env::var(key).is_ok_and(|value| !value.is_empty())),
            ..Self::default()
        }
    }

    pub fn cancel(&mut self) {
        self.generation = Arc::new(());
    }

    pub fn muted(&self) -> bool {
        self.snooze.is_some_and(|t| t > Instant::now())
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        if self.tray.is_some() {
            Subscription::run(Tray::events).map(Msg::Tray)
        } else {
            Subscription::none()
        }
    }
}

impl App {
    pub(super) fn offline(&self) -> bool {
        self.replay.as_ref().is_some_and(|r| r.live.is_none())
    }

    pub(super) fn notifying(&self) -> bool {
        self.replay.is_none()
            && self.log.alerts.enabled
            && self
                .options
                .notifications
                .unwrap_or(self.log.alerts.desktop_notifications)
    }

    pub(super) fn toggle_snooze(&mut self) {
        if self.notifying() {
            self.companion.cancel();
            self.companion.snooze =
                (!self.companion.muted()).then(|| Instant::now() + Duration::from_secs(15 * 60));
        }
    }

    pub(super) fn new_notice(&self, previous: [bool; 2]) -> Option<Notice> {
        if !self.notifying()
            || self.companion.muted()
            || self.paused
            || self.hold.is_some()
            || self.preview_history
        {
            return None;
        }
        let s = self.log.data.back()?;
        Notice::rising(
            if s.gap_before { [false; 2] } else { previous },
            self.log.active,
            [s.cpu, s.ram],
        )
    }

    pub(super) fn dispatch(&self, notice: Notice) -> Task<Msg> {
        let valid = Arc::downgrade(&self.companion.generation);
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || valid.upgrade().map(|_| notice.deliver()))
                    .await
                    .unwrap_or(Some(false))
            },
            Msg::Delivered,
        )
    }

    pub(super) fn refresh_tray(&mut self) {
        if !self.options.tray || self.offline() {
            self.companion.tray = None;
            self.companion.tray_failed = false;
            return;
        }
        if self.companion.tray_failed {
            return;
        }
        // Called from update, on the event thread after the window exists.
        if self.companion.tray.is_none() {
            match Tray::open(!self.companion.wayland) {
                Ok(tray) => self.companion.tray = Some(tray),
                Err(e) => {
                    eprintln!("RustTop tray unavailable: {e}");
                    self.companion.tray_failed = true;
                    return;
                }
            }
        }
        let muted = self.notifying().then(|| self.companion.muted());
        let status = if self.replay.is_some() {
            "Viewing recording".into()
        } else if self.paused {
            "Recording paused".into()
        } else if self.stale() || self.resume_after.is_some() {
            "Waiting for fresh readings".into()
        } else if let Some(s) = self.log.data.back() {
            format!("CPU {:.0}%   ·   RAM {:.0}%", s.cpu, s.ram)
        } else {
            "Reading system metrics…".into()
        };
        if let Some(tray) = &mut self.companion.tray {
            tray.update(status, muted);
        }
    }

    pub(super) fn tray_action(&mut self, action: Action) -> Task<Msg> {
        if self.companion.tray.is_none()
            || (self.companion.wayland && matches!(action, Action::Show | Action::Minimize))
        {
            return Task::none();
        }
        self.ending.stage = end::Stage::Idle;
        self.drag = None;
        self.preview_history = false;
        match action {
            Action::Show => window::get_latest()
                .and_then(|id| Task::batch([window::minimize(id, false), window::gain_focus(id)])),
            Action::Minimize => window::get_latest().and_then(|id| window::minimize(id, true)),
            Action::Snooze => {
                self.toggle_snooze();
                self.refresh_tray();
                Task::none()
            }
            Action::Quit => {
                self.companion.cancel();
                self.save();
                iced::exit()
            }
        }
    }
}
