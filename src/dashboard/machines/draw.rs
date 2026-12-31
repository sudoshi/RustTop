//! Native RustTop surfaces and typography.
use super::*;
use charts::short;
use controls::{panel_box, Action, Control, LIST};

pub(super) fn rule(f: &mut Frame, x: f32, right: f32, y: f32) {
    f.fill_rectangle(p(x, y), Size::new(right - x, 1.), c(WH, 0.11));
}
impl Network {
    pub fn draw(&self, f: &mut Frame, size: Size, icon: &Handle, hover: Option<Point>) {
        f.draw_image(r(12., 11., 42., 42.), icon);
        text(f, 62., 32., "RustTop", 22., WH, H::Left, true);
        line(f, p(168., 22.), p(168., 42.), 0x434649, 1., 1.);
        label(f, 185., 32., "Local network", 16., WH);
        if self.running {
            f.fill(&Path::circle(p(325., 32.), 3.5), c(GN, 1.));
            label(
                f,
                337.,
                32.,
                if self.state.loopback {
                    "Sharing on loopback"
                } else {
                    "Sharing on"
                },
                13.,
                GN,
            );
        }
        if self.page == Page::Board {
            self.draw_board(f, size);
        } else {
            for right in [false, true] {
                f.fill(&shape(panel_box(size, right), 10.), c(0x191b1e, 1.));
            }
            let left = panel_box(size, false);
            let x = left.x + 23.;
            let y = panel_box(size, true).x + 23.;
            let wide = left.width - 46.;
            match self.page {
                Page::Share => self.draw_sharing(f, x, y, wide),
                Page::Add => self.draw_add(f, x, y, wide),
                Page::Access => self.draw_access(f, x, y, wide),
                _ => (),
            }
        }
        for item in self.controls(size) {
            self.draw_control(f, item, hover);
        }
        self.draw_footer(f, size);
    }
    fn draw_footer(&self, f: &mut Frame, size: Size) {
        let y = size.height - 47.;
        if let Some(request) = &self.confirm {
            let (message, name) = match request {
                Pending::Revoke(_, name) => ("Revoke this viewer's access", name),
                Pending::Forget(_, name) => ("Remove this machine from your list", name),
            };
            label(f, 34., y, format!("{message} — {name}?"), 15., WH);
            return;
        }
        let (count, n) = self.pages(size);
        if count > n {
            end(
                f,
                size.width - 282.,
                y,
                format!(
                    "{}–{} of {count}",
                    self.offset + 1,
                    (self.offset + n).min(count)
                ),
                13.,
                MUT,
            );
        }
        let hint=match self.page{
            Page::Board=>"T   Switch view    ·    1–4   Pages    ·    F3   Back to dashboard",
            Page::Add=>"Tab   Next field    ·    Delete   Clear    ·    Enter   Continue    ·    Esc   Back",
            Page::Share|Page::Access=>"Tab   Next control    ·    Enter   Choose    ·    Esc   Back",
        };
        let (message, color) = if self.working {
            ("Working…", MUT)
        } else {
            match &self.feedback {
                Some(Err(e)) => (e.as_str(), OR),
                Some(Ok(s)) => (s.as_str(), GN),
                None => (hint, MUT),
            }
        };
        label(
            f,
            34.,
            y,
            short(message, if count > n { 87 } else { 99 }),
            13.,
            color,
        );
        if count <= n {
            end(
                f,
                size.width - 34.,
                y,
                "Read-only   ·   No remote process access",
                13.,
                MUT,
            )
        }
    }

    fn draw_sharing(&self, f: &mut Frame, x: f32, y: f32, wide: f32) {
        title(f, x, 104., "Share this machine");
        label(
            f,
            x,
            135.,
            "Only paired viewers can read your aggregate load and temperatures.",
            14.,
            MUT,
        );
        label(f, x, 171., "Machine name", 13., WH);
        label(f, x, 258., "Update every", 13., WH);
        rule(f, x, x + wide, 328.);
        rule(f, x, x + wide, 584.);
        label(
            f,
            x,
            612.,
            if self.name != self.state.name {
                "Save your new name before sharing, or use Esc while editing to undo."
            } else if !self.profile.as_ref().is_some_and(Profile::default_location) {
                "Sign-in startup uses the default profile only."
            } else if self.running {
                "Stop sharing to change the background or tray options."
            } else {
                "Start sharing to enable automatic launch at sign-in."
            },
            14.,
            WH,
        );
        label(
            f,
            x,
            640.,
            "Discovery advertises your chosen name, operating system and address.",
            13.,
            MUT,
        );
        label(
            f,
            x,
            663.,
            "Stopping sharing disconnects viewers. Revoke access to remove a viewer.",
            13.,
            MUT,
        );

        title(f, y, 104., "Pair a viewer");
        label(
            f,
            y,
            135.,
            "In RustTop on the other computer, choose Add machine.",
            14.,
            MUT,
        );
        let box_rect = r(y, 168., wide, 149.);
        f.fill(&shape(box_rect, 9.), c(BACKDROP, 0.68));
        let mid = box_rect.center_x();
        if let Some(inv) = self
            .state
            .invitation
            .as_ref()
            .filter(|i| i.open() && self.running && self.reveal.as_ref() == Some(&i.id))
        {
            label(f, y + 18., 195., "One-time code", 13., MUT);
            center(
                f,
                mid,
                241.,
                format!("{}   {}", &inv.pin[..3], &inv.pin[3..]),
                36.,
                WH,
            );
            center(
                f,
                mid,
                289.,
                format!(
                    "Expires in {} s   ·   {} attempts left",
                    inv.remaining(),
                    5u8.saturating_sub(inv.attempts)
                ),
                13.,
                PU,
            );
        } else {
            let (head, sub) = if !self.running {
                (
                    "Sharing is off",
                    "Start sharing when you are ready to pair.",
                )
            } else if self.state.viewers.len() >= lan::LIMIT {
                (
                    "Viewer limit reached",
                    "Remove a viewer in Access before pairing again.",
                )
            } else if self.state.invitation.as_ref().is_some_and(|i| i.open()) {
                (
                    "A code is active",
                    "Create a new code to replace the previous one.",
                )
            } else if self.reveal.is_some() {
                (
                    "Code used or expired",
                    "Check Access to see who can view this machine.",
                )
            } else {
                (
                    "Ready to pair",
                    "A code works once and expires in two minutes.",
                )
            };
            center(f, mid, 224., head, 18., WH);
            center(f, mid, 260., sub, 14., MUT);
        }
        rule(f, y, y + wide, 416.);
        title(f, y, 446., "Manual connection");
        label(
            f,
            y,
            475.,
            "If discovery is unavailable, enter an address on the viewing computer.",
            14.,
            MUT,
        );
        if self.ips.is_empty() {
            label(f, y, 515., "Waiting for a private IPv4 address", 14., OR);
        }
        for (i, ip) in self.ips.iter().take(4).enumerate() {
            label(
                f,
                y,
                515. + i as f32 * 26.,
                format!("{ip}:{}", self.state.port),
                15.,
                WH,
            );
        }
        if self.state.loopback {
            label(
                f,
                y,
                636.,
                "Loopback mode limits connections to this computer.",
                14.,
                OR,
            );
        } else {
            label(
                f,
                y,
                636.,
                "Use a trusted local network. Pairing and readings are encrypted.",
                14.,
                MUT,
            );
        }
        label(
            f,
            y,
            662.,
            format!(
                "{} of {} viewer slots used",
                self.state.viewers.len(),
                lan::LIMIT
            ),
            13.,
            MUT,
        );
        if cfg!(windows) && !self.state.loopback {
            let discovery = if self.state.discoverable {
                " · UDP 5353"
            } else {
                ""
            };
            end(
                f,
                y + wide,
                662.,
                format!(
                    "Windows Firewall · Private · TCP {}{discovery}",
                    self.state.port
                ),
                12.,
                MUT,
            );
        }
    }

    fn draw_add(&self, f: &mut Frame, x: f32, y: f32, wide: f32) {
        title(f, x, 104., "Nearby machines");
        label(
            f,
            x,
            135.,
            "Choose a computer running RustTop with sharing and discovery on.",
            14.,
            MUT,
        );
        if self.offers.is_empty() {
            center(
                f,
                x + wide / 2.,
                354.,
                if self.discovery_failed {
                    "Discovery is unavailable"
                } else {
                    "Looking for RustTop machines…"
                },
                17.,
                WH,
            );
            center(
                f,
                x + wide / 2.,
                386.,
                "You can also enter a private address on the right.",
                14.,
                MUT,
            );
        }
        title(f, y, 104., "Add machine");
        label(
            f,
            y,
            135.,
            "On that computer, open Preferences, choose LAN monitoring and share.",
            14.,
            MUT,
        );
        label(
            f,
            y,
            176.,
            "Private IPv4 address or address with port",
            13.,
            WH,
        );
        label(
            f,
            y,
            290.,
            "Six-digit code from the sharing machine",
            13.,
            WH,
        );
        label(
            f,
            y,
            379.,
            "Ask for a new code if it expires. Each code works once.",
            13.,
            MUT,
        );
        rule(f, y, y + wide, 485.);
        title(f, y, 518., "What you can see");
        label(
            f,
            y,
            549.,
            "RAM, CPU and GPU load, temperatures, disk capacity and network rates.",
            14.,
            WH,
        );
        label(
            f,
            y,
            579.,
            "No process lists, files, commands or remote controls.",
            14.,
            MUT,
        );
        label(
            f,
            y,
            623.,
            "Pair only with a computer you recognize. Your machine name will be",
            14.,
            MUT,
        );
        label(
            f,
            y,
            646.,
            "shown in its Access list. Change your name in Sharing.",
            14.,
            MUT,
        );
    }

    fn draw_access(&self, f: &mut Frame, x: f32, y: f32, wide: f32) {
        for (start, side) in [(x, false), (y, true)] {
            let (count, heading, sub, empty) = if side {
                (
                    self.state.viewers.len(),
                    "Viewers",
                    "Revoke access to your readings on this machine.",
                    "No viewers have access.",
                )
            } else {
                (
                    self.state.machines.len(),
                    "Saved machines",
                    "Forget a machine to remove it and its saved key from this viewer.",
                    "No saved machines.",
                )
            };
            title(f, start, 104., heading);
            end(
                f,
                start + wide,
                104.,
                format!("{count} / {}", lan::LIMIT),
                13.,
                MUT,
            );
            label(f, start, 135., sub, 14., MUT);
            if self.offset >= count {
                center(
                    f,
                    start + wide / 2.,
                    366.,
                    if count == 0 {
                        empty
                    } else {
                        "No entries on this page."
                    },
                    15.,
                    MUT,
                )
            }
            for (j, i) in (self.offset..count).take(LIST).enumerate() {
                let top = 160. + 60. * j as f32;
                let (name, detail) = if side {
                    let v = &self.state.viewers[i];
                    (&v.name, format!("Viewer   ·   {}", &v.grant.id[..8]))
                } else {
                    let m = &self.state.machines[i];
                    (
                        &m.host.name,
                        format!(
                            "{}  ·  {}  ·  Viewer {}",
                            m.host.os,
                            m.addr,
                            &m.grant.id[..8]
                        ),
                    )
                };
                rule(f, start, start + wide, top);
                label(f, start, top + 20., short(name, 28), 15., WH);
                label(f, start, top + 41., detail, 12., MUT);
            }
        }
        label(
            f,
            x,
            665.,
            "To reconnect after forgetting a machine, pair again.",
            13.,
            MUT,
        );
        label(
            f,
            y,
            665.,
            "Each viewer needs a new code after you revoke it.",
            13.,
            MUT,
        );
    }

    fn draw_control(&self, f: &mut Frame, item: Control, hover: Option<Point>) {
        use Action::*;
        let b = item.area;
        let y = b.center_y();
        let highlighted = item.active
            && (self.focus == Some(item.action) || hover.is_some_and(|p| b.contains(p)));
        let toggle = match item.action {
            Discover => Some((
                "Allow discovery on the local network",
                self.state.discoverable && !self.state.loopback,
            )),
            Background => Some((
                "Keep sharing after the window closes",
                self.state.background,
            )),
            Login => Some(("Start agent at sign-in", self.state.login)),
            Tray => Some(("Show agent in menu bar or tray", self.state.tray)),
            _ => None,
        };
        if let Some((name, on)) = toggle {
            f.fill(
                &shape(b, 6.),
                c(0x2b2d2e, if item.active { 1. } else { 0.38 }),
            );
            label(
                f,
                b.x + 14.,
                y,
                name,
                14.,
                if item.active { WH } else { MUT },
            );
            end(
                f,
                b.x + b.width - 15.,
                y,
                if on { "On" } else { "Off" },
                14.,
                if on { GN } else { MUT },
            );
        } else if let Edit(field) = item.action {
            f.fill(&shape(b, 6.), c(BACKDROP, 0.85));
            let (value, prompt) = match field {
                Field::Address => (self.address.clone(), "192.168.1.25"),
                Field::Code => ("•  ".repeat(self.code.len()), "Enter six digits"),
                Field::Name => (self.name.clone(), "Machine name"),
            };
            let focused = self.field == Some(field);
            if value.is_empty() && !focused {
                label(f, b.x + 13., y, prompt, 15., MUT)
            } else {
                label(
                    f,
                    b.x + 13.,
                    y,
                    if focused {
                        format!("{value}│")
                    } else {
                        value
                    },
                    if field == Field::Code { 21. } else { 15. },
                    WH,
                );
            }
            if focused {
                panel(f, b, CY, true)
            }
        } else if let Offer(i) = item.action {
            let o = &self.offers[i];
            let current = Some(&o.host.id) == self.expected.as_ref();
            f.fill(
                &shape(b, 6.),
                c(0x2b2d2e, if current || highlighted { 1. } else { 0.43 }),
            );
            label(f, b.x + 12., y - 9., short(&o.host.name, 26), 15., WH);
            label(f, b.x + 12., y + 11., &o.host.os, 12., MUT);
            end(
                f,
                b.x + b.width - 12.,
                y,
                o.addr,
                13.,
                if current { CY } else { MUT },
            );
        } else if !matches!(item.action, Sort(_)) {
            let mut selected = false;
            let name = match item.action {
                Page(page) => {
                    selected = page == self.page;
                    match page {
                        super::Page::Board => "Machines",
                        super::Page::Add => "Add machine",
                        super::Page::Share => "Sharing",
                        super::Page::Access => "Access",
                    }
                }
                Close => "Dashboard",
                Bars => {
                    selected = !self.trends;
                    "Bars"
                }
                Trends => {
                    selected = self.trends;
                    "60 s trends"
                }
                Prev => "Previous",
                Next => "Next",
                Pair => {
                    selected = true;
                    "Pair machine"
                }
                SaveName => "Save name",
                ToggleShare => {
                    selected = !self.running;
                    if self.running {
                        "Stop sharing"
                    } else {
                        "Start sharing"
                    }
                }
                Interval(n) => {
                    selected = n == self.state.interval;
                    match n {
                        1 => "1 s",
                        2 => "2 s",
                        5 => "5 s",
                        _ => "10 s",
                    }
                }
                Issue => {
                    selected = true;
                    if self.state.invitation.as_ref().is_some_and(|i| i.open()) {
                        "Replace code"
                    } else {
                        "Create code"
                    }
                }
                CancelCode => "Cancel code",
                Revoke(_) => "Revoke",
                Forget(_) => "Forget",
                Cancel => "Cancel",
                Confirm => {
                    selected = true;
                    if matches!(self.confirm, Some(Pending::Revoke(..))) {
                        "Revoke"
                    } else {
                        "Forget"
                    }
                }
                _ => return,
            };
            if item.active || selected && (self.working || self.confirm.is_some()) {
                button(f, b, name, selected)
            } else {
                center(f, b.center_x(), y, name, 13., MUT)
            }
        }
        if highlighted {
            f.stroke(
                &shape(b, 6.),
                Stroke::default().with_width(1.4).with_color(c(WH, 0.76)),
            );
        }
    }
}

impl Row {
    pub(super) fn trace(&self, f: &mut Frame, b: Rect, k: usize, now: Instant, max: f32, col: u32) {
        let baseline = b.y + b.height;
        f.fill_rectangle(p(b.x, baseline), Size::new(b.width, 1.), c(WH, 0.10));
        let mut previous = None;
        let mut last: Option<Point> = None;
        let line = Path::new(|path| {
            for &(when, reading) in &self.samples {
                let age = now.saturating_duration_since(when).as_secs_f32();
                if age > 60. {
                    continue;
                }
                let Some(value) = reading.values()[k] else {
                    previous = None;
                    continue;
                };
                let pt = p(
                    b.x + b.width * (1. - age / 60.),
                    baseline - b.height * (value / max).clamp(0., 1.),
                );
                if previous.is_some_and(|last| {
                    when.duration_since(last) <= self.period * 2 + Duration::from_secs(1)
                }) {
                    // Some software renderers cull strokes with zero height.
                    if let Some(prev) = last.filter(|prev| prev.y == pt.y) {
                        f.fill_rectangle(
                            p(prev.x, pt.y - 0.65),
                            Size::new(pt.x - prev.x, 1.3),
                            c(col, 1.),
                        );
                    }
                    path.line_to(pt)
                } else {
                    path.move_to(pt)
                }
                previous = Some(when);
                last = Some(pt);
            }
        });
        f.stroke(
            &line,
            Stroke::default().with_color(c(col, 1.)).with_width(1.6),
        );
        if let Some(pt) = last {
            f.fill(&Path::circle(pt, 2.), c(col, 1.))
        }
    }
}
