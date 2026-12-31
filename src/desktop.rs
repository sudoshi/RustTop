//! Native desktop adapters. All tray handles remain on the iced event thread.
//! The notification worker receives aggregate readings, never process details.
use std::time::Duration;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

#[cfg(any(target_os = "macos", windows))]
const APP_ID: &str = "io.github.sudoshi.RustTop";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Show,
    Minimize,
    Snooze,
    Quit,
}

impl Action {
    fn decode(id: &str) -> Option<Self> {
        match id {
            "rusttop-show" => Some(Self::Show),
            "rusttop-minimize" => Some(Self::Minimize),
            "rusttop-snooze" => Some(Self::Snooze),
            "rusttop-quit" => Some(Self::Quit),
            _ => None,
        }
    }
}

pub struct Tray {
    icon: TrayIcon,
    line: MenuItem,
    snooze: MenuItem,
    last: String,
    snooze_state: Option<bool>,
}
impl Tray {
    pub fn open(window_controls: bool) -> Result<Self, Box<dyn std::error::Error>> {
        // Discard any commands left from a previous tray.
        while MenuEvent::receiver().try_recv().is_ok() {}
        let line = MenuItem::new("RustTop", false, None);
        let show = MenuItem::with_id("rusttop-show", "Show RustTop", true, None);
        let minimize = MenuItem::with_id("rusttop-minimize", "Minimize window", true, None);
        let snooze = MenuItem::with_id(
            "rusttop-snooze",
            "Snooze notifications for 15 min",
            false,
            None,
        );
        let quit = MenuItem::with_id("rusttop-quit", "Quit RustTop", true, None);
        let menu = Menu::with_items(&[&line])?;
        if window_controls {
            menu.append_items(&[&show, &minimize])?;
        }
        menu.append_items(&[&snooze, &quit])?;
        let pixels = image::load_from_memory(include_bytes!("../assets/icons/rust_top_32.png"))?
            .into_rgba8();
        let icon = Icon::from_rgba(pixels.into_raw(), 32, 32)?;
        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip("RustTop")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(true)
            .with_menu_on_right_click(true)
            .build()?;
        Ok(Self {
            icon,
            line,
            snooze,
            last: String::new(),
            snooze_state: None,
        })
    }

    pub fn update(&mut self, status: String, muted: Option<bool>) {
        if self.last != status {
            self.line.set_text(&status);
            let _ = self
                .icon
                .set_tooltip(Some(format!("RustTop   ·   {status}")));
            self.last = status;
        }
        if self.snooze_state != muted {
            self.snooze.set_enabled(muted.is_some());
            self.snooze.set_text(if muted == Some(true) {
                "Resume notifications"
            } else {
                "Snooze notifications for 15 min"
            });
            self.snooze_state = muted;
        }
    }

    pub fn events() -> impl iced::futures::Stream<Item = Action> {
        // Only actual menu actions wake the window. Dropping this subscription
        // cancels the async wait without leaving a blocked receiver thread.
        iced::futures::stream::unfold((), |()| async {
            loop {
                while let Ok(event) = MenuEvent::receiver().try_recv() {
                    if let Some(action) = Action::decode(event.id().as_ref()) {
                        return Some((action, ()));
                    }
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
        })
    }
}

#[derive(Debug, PartialEq)]
pub struct Notice {
    pub cpu: Option<f32>,
    pub ram: Option<f32>,
}

impl Notice {
    /// Simultaneous threshold crossings share one banner.
    pub fn rising(before: [bool; 2], active: [bool; 2], readings: [f32; 2]) -> Option<Self> {
        let [cpu, ram] = [0, 1]
            .map(|i| (active[i] && !before[i] && readings[i].is_finite()).then_some(readings[i]));
        (cpu.is_some() || ram.is_some()).then_some(Self { cpu, ram })
    }
    pub fn deliver(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            static APP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if !*APP.get_or_init(|| notify_rust::set_application(APP_ID).is_ok()) {
                return false;
            }
        }
        let summary = match (self.cpu, self.ram) {
            (Some(c), Some(r)) => format!("High CPU ({c:.0}%) and memory ({r:.0}%)"),
            (Some(c), None) => format!("High CPU usage ({c:.0}%)"),
            (None, Some(r)) => format!("High memory usage ({r:.0}%)"),
            _ => return false,
        };
        let mut notice = notify_rust::Notification::new();
        notice
            .appname("RustTop")
            .summary(&summary)
            .body("Open the RustTop flight recorder to inspect recent readings.");
        #[cfg(windows)]
        notice.app_id(APP_ID);
        #[cfg(target_os = "linux")]
        notice.icon("rust_top");
        notice.show().is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_actions_are_explicit_and_closed_to_unknown_commands() {
        for (s, a) in [
            ("rusttop-show", Action::Show),
            ("rusttop-minimize", Action::Minimize),
            ("rusttop-snooze", Action::Snooze),
            ("rusttop-quit", Action::Quit),
        ] {
            assert_eq!(Action::decode(s), Some(a));
        }
        assert_eq!(Action::decode("quit"), None);
    }
}
