use super::charts::{short, temperature, TERMS};
use super::*;
impl App {
    pub(super) fn top(&self, f: &mut Frame, v: View) {
        let s = self.log.get(v.at);

        f.draw_image(r(12., 11., 42., 42.), &self.icon);
        text(f, 62., 32., "RustTop", 22., WH, H::Left, true);
        line(f, p(168., 22.), p(168., 42.), 0x434649, 1., 1.);
        if self.edit {
            let hint = match self.layout_focus {
                Some(7) => "Arrow keys to resize  ·  Tab next",
                Some(_) => "Arrow keys to move  ·  Tab next",
                None => "Drag panels or press Tab",
            };
            label(f, 185., 32., hint, 14., WH);
            button(
                f,
                r(420. + self.extra(), 15., 140., 34.),
                if self.translucent {
                    "Translucent"
                } else {
                    "Opaque"
                },
                self.translucent,
            );
        } else if let Some((_, at)) = self
            .copied
            .as_ref()
            .filter(|(t, _)| t.elapsed() < Duration::from_secs(2))
        {
            label(
                f,
                185.,
                32.,
                format!("Summary sent to clipboard  ·  {at}"),
                13.,
                WH,
            );
        } else if let Some(id) = v.focus {
            if let Some(task) = s.find(id) {
                label(
                    f,
                    185.,
                    22.,
                    format!("{}  ·  PID {}", short(&task.name, 25), id.0),
                    13.,
                    WH,
                );
                label(
                    f,
                    185.,
                    43.,
                    format!(
                        "{}   {}   {}",
                        if self.selected.is_some() {
                            "Locked"
                        } else {
                            "Preview"
                        },
                        if self.drawer().is_some() {
                            format!(
                                "{:.1}% of system CPU",
                                task.cpu / s.threads.len().max(1) as f32
                            )
                        } else {
                            format!("{:.1}% CPU", task.cpu)
                        },
                        bytes(task.memory)
                    ),
                    12.,
                    CY,
                );
            } else {
                label(
                    f,
                    185.,
                    32.,
                    format!("PID {} unavailable  ·  Esc clears", id.0),
                    13.,
                    OR,
                );
            }
        } else {
            let state = if self.replay.is_some() {
                "Archive"
            } else if self.paused {
                "Paused"
            } else if self.resume_after.is_some() {
                "Resuming"
            } else if self.stale() {
                "Stale"
            } else if v.probing {
                "Replay"
            } else {
                "Live"
            };
            f.fill(
                &Path::circle(p(189., 32.), 3.5),
                c(if self.paused || self.stale() { OR } else { GN }, 1.),
            );
            label(
                f,
                202.,
                32.,
                format!("{state}  ·  {} ms", (self.log.max_gap - 150) / 2),
                13.,
                MUT,
            );
            if let Some(&(_, id)) = self
                .log
                .events
                .iter()
                .rev()
                .find(|e| e.0 <= v.at)
                .filter(|e| v.at - e.0 < 4000)
            {
                label(f, 370., 32., history::LABELS[id], 13., OR);
            } else if self.lan.running && self.replay.is_none() {
                label(f, 370., 32., "LAN sharing on", 13., GN);
            }
        }
        f.with_save(|f| {
            f.translate(iced::Vector::new(self.extra(), 0.));
            if !self.edit {
                button(
                    f,
                    tools::help_button(),
                    "?",
                    matches!(self.tool, Some(tools::Tool::Help(_))),
                );
            }
            button(f, history_button(), "Recorder", self.recorder);
            button(
                f,
                float_button(),
                if self.floating { "Window" } else { "Float" },
                self.floating,
            );
            if let Some(replay) = &self.replay {
                button(
                    f,
                    now_button(),
                    if replay.live.is_some() {
                        "Exit replay  ·  L"
                    } else {
                        "Read-only"
                    },
                    true,
                );
            } else if v.probing {
                button(
                    f,
                    now_button(),
                    &format!(
                        "−{}s  ·  {}",
                        (self.log.last() - v.at) / 1000,
                        if self.paused { "Latest" } else { "Live" }
                    ),
                    true,
                );
            } else {
                let (time, dot, color) = if self.paused {
                    ("Stopped", OR, MUT)
                } else if self.resume_after.is_some() {
                    ("Waiting", OR, MUT)
                } else if self.stale() {
                    ("Stale", OR, MUT)
                } else {
                    match self.log.active {
                        [true, true] => ("CPU + RAM alert", RED, RED),
                        [true, false] => ("CPU alert", RED, RED),
                        [false, true] => ("RAM alert", RED, RED),
                        _ if self
                            .log
                            .cleared
                            .is_some_and(|ms| v.at.saturating_sub(ms) < 4000) =>
                        {
                            ("Alert cleared", GN, GN)
                        }
                        _ => ("Recording", RED, MUT),
                    }
                };
                f.fill(&Path::circle(p(827., 32.), 3.5), c(dot, 1.));
                label(f, 840., 32., time, 13., color);
            }
            for (idx, (x, w, name)) in [
                (
                    958.,
                    112.,
                    if self.edit {
                        "Reset"
                    } else if self.replay.is_some() {
                        "Files"
                    } else if self.paused {
                        "Resume"
                    } else {
                        "Pause"
                    },
                ),
                (1078., 122., if self.edit { "Done" } else { "Layout" }),
                (1208., 96., "Mini"),
            ]
            .iter()
            .copied()
            .enumerate()
            {
                let accent = idx == 2;
                let col = if accent { 0x121314 } else { WH };
                f.fill(
                    &shape(r(x, 15., w, 34.), 8.),
                    c(if accent { CY } else { 0x242629 }, 1.),
                );
                let a = x + w / 2. - if idx == 2 { 24. } else { 31. };
                if idx == 0 && !self.edit && !self.paused && self.replay.is_none() {
                    for dx in [1., 7.] {
                        f.fill_rectangle(p(a + dx, 27.), Size::new(2.4, 10.), c(col, 1.));
                    }
                } else if idx == 1 && !self.edit {
                    for j in 0..4 {
                        f.fill(
                            &shape(
                                r(a + (j % 2) as f32 * 7., 26. + (j / 2) as f32 * 7., 5., 5.),
                                1.,
                            ),
                            c(col, 1.),
                        )
                    }
                } else if idx == 2 {
                    f.stroke(
                        &shape(r(a, 27., 14., 10.), 2.),
                        Stroke::default().with_width(1.5).with_color(c(col, 1.)),
                    );
                    f.fill_rectangle(p(a + 7., 32.), Size::new(5., 3.), c(col, 1.));
                }
                center(
                    f,
                    x + w / 2.
                        + if idx == 2
                            || (!self.edit && (idx == 1 || (!self.paused && self.replay.is_none())))
                        {
                            11.
                        } else {
                            0.
                        },
                    32.,
                    name,
                    13.5,
                    col,
                );
            }
        });
    }
    pub(super) fn table(&self, f: &mut Frame, v: View) {
        let b = self.processes();
        let (x, w) = (b.x, b.width);
        let right = x + w - 18.;
        let field = self.search();
        let cy = field.center_y();
        title(f, x + 18., cy, "Processes");
        let rows = self.rows_at(v.at);
        if v.probing {
            label(
                f,
                x + 148.,
                cy,
                format!(
                    "{}   {}",
                    if self.log.get(v.at).archived {
                        "Partial"
                    } else {
                        "Replay"
                    },
                    self.log.get(v.at).time
                ),
                12.5,
                OR,
            );
        }
        if !v.probing {
            if let Some(b) = self.inspector_button() {
                button(f, b, "I   Inspect", false);
            }
        }
        label(f, x + 106., cy, rows.len(), 12.5, MUT);
        let search = shape(field, 7.);
        f.fill(&search, c(0x121416, 1.));
        if self.filter.is_some() {
            f.stroke(&search, Stroke::default().with_color(c(CY, 1.)))
        }
        f.stroke(
            &Path::circle(p(field.x + 16., cy - 1.), 5.),
            Stroke::default().with_width(1.5).with_color(c(MUT, 1.)),
        );
        line(
            f,
            p(field.x + 20., cy + 3.),
            p(field.x + 24., cy + 7.),
            MUT,
            1.,
            1.5,
        );
        label(
            f,
            field.x + 33.,
            cy,
            self.filter
                .as_ref()
                .map(|q| format!("{q}|"))
                .unwrap_or("Name or PID".into()),
            13.,
            if self.filter.is_some() { WH } else { MUT },
        );
        if self.filter.is_none() {
            end(f, right - 10., cy, "/", 13., MUT)
        }
        label(f, x + 144., ROW_TOP - 17., "30s", 11.5, MUT);
        let cols = self.columns();
        for (j, &h) in ["Name", "CPU/core", "Memory", "PID", "Status"]
            .iter()
            .enumerate()
        {
            let s = if j == self.sort {
                format!("{} {}", h, if self.desc { "↓" } else { "↑" })
            } else {
                h.to_string()
            };
            text(
                f,
                cols[j],
                ROW_TOP - 17.,
                s,
                12.5,
                if j == self.sort { CY } else { MUT },
                if j == 0 { H::Left } else { H::Right },
                true,
            )
        }
        line(f, p(x + 16., ROW_TOP), p(right, ROW_TOP), WH, 0.036, 1.);
        if rows.is_empty() {
            center(
                f,
                x + w / 2.,
                b.center_y(),
                "No matches. Esc clears the filter.",
                14.,
                MUT,
            )
        }

        let page = self.page();
        let max = rows.len().saturating_sub(page);
        let skip = self.row_start(&rows, v.at);
        if max > 0 {
            let height = self.rows_height() - 2.;
            let len = (height * page as f32 / rows.len() as f32).max(20.);
            let y = ROW_TOP + (height - len) * skip as f32 / max as f32;
            f.fill(&shape(r(x + w - 7., y, 3., len), 1.5), c(MUT, 0.58));
        }
        for (j, i) in rows.into_iter().skip(skip).take(page).enumerate() {
            let task = &self.log.get(v.at).tasks[i];
            let key = task.key;
            let cpu = task.cpu;
            let mem = task.memory;
            let dim = v.focus.is_some() && v.focus != Some(key);
            let ink = if dim { DIM } else { WH };
            let y = ROW_TOP + (j as f32 + 0.5) * ROW_H;
            if v.focus == Some(key) {
                f.fill(
                    &shape(r(x + 7., y - ROW_H / 2., w - 14., ROW_H), 7.),
                    c(CY, 0.19),
                );
                if self.keyboard_row || settings::annotate() {
                    f.fill(&shape(r(x + 9., y - 8., 3., 16.), 1.5), c(CY, 1.));
                }
            } else if j % 4 == 0 && j > 0 {
                line(f, p(x + 18., y - 12.), p(right, y - 12.), 0x2b2d30, 1., 1.);
            }
            label(f, cols[0], y, short(&task.name, 13), 13.5, ink);
            let a = cols[1];
            let start = x + 144.;
            let plot = r(start, y - 7., a - 76. - start, 14.);

            let scale = self
                .log
                .range(v.at, 30_000)
                .filter_map(|s| s.find(key))
                .map(|p| p.cpu)
                .fold(100., f32::max);
            self.trace(
                f,
                plot,
                v.at,
                30_000,
                |s| s.find(key).map(|p| p.cpu * 100. / scale),
                if cpu > 10. { CY } else { MUT },
                if dim { 0.42 } else { 1. },
                1.3,
            );
            end(f, a, y, format!("{cpu:.1}%"), 13., ink);
            end(f, cols[2], y, bytes(mem), 13., if dim { DIM } else { PU });
            end(f, cols[3], y, key.0, 13., MUT);
            end(
                f,
                cols[4],
                y,
                short(&format!("{:?}", task.status), 9),
                12.6,
                MUT,
            );
        }
        self.draw_end_bar(f, v.at);
    }
    pub(super) fn compact(&self, f: &mut Frame) {
        let v = self.snapshot(None);
        let s = self.log.get(v.at);
        f.draw_image(r(10., 6., 42., 42.), &self.icon);
        title(
            f,
            55.,
            27.,
            if self.replay.is_some() {
                "Archive"
            } else if self.hold.is_some() {
                "Replay"
            } else {
                "RustTop"
            },
        );
        button(
            f,
            r(153., 11., 84., 32.),
            if let Some(replay) = &self.replay {
                if replay.live.is_some() {
                    "Exit"
                } else {
                    "Latest"
                }
            } else if self.paused {
                "Resume"
            } else {
                "Pause"
            },
            self.paused,
        );
        button(
            f,
            r(245., 11., 84., 32.),
            if self.pin { "Unpin" } else { "Pin" },
            self.pin,
        );
        button(f, r(337., 11., 87., 32.), "Expand", true);
        panel(f, r(12., 54., 414., 224.), CY, false);
        for i in 0..3 {
            dial(
                f,
                84. + i as f32 * 135.,
                118.,
                44.,
                self.animated(v, i),
                ["CPU", "RAM", "GPU"][i],
            );
        }
        line(f, p(28., 176.), p(408., 176.), 0x323538, 1., 1.);
        label(f, 30., 193., "Avg", 12., MUT);
        for (j, term) in TERMS.iter().enumerate() {
            let x = 154. + j as f32 * 82.;
            end(f, x, 193., term, 12., MUT);
            for i in 0..3 {
                let y = 216. + 23. * i as f32;
                if j == 0 {
                    label(f, 30., y, NAMES[i], 13., COLORS[i]);
                }
                end(f, x, y, self.avg(v.at, i, j), 13., WH);
            }
        }

        let task = s.tasks.iter().max_by(|a, b| a.cpu.total_cmp(&b.cpu));
        let disk = s.disks.first();
        for (j, (a, b)) in [
            (
                format!("Down  {}", rate(s.network[0])),
                format!("Up  {}", rate(s.network[1])),
            ),
            (
                disk.map(|d| format!("Storage   {:.0}% used", d.usage_percent))
                    .unwrap_or("Storage".into()),
                disk.map(|d| format!("{} free", bytes(d.available_space)))
                    .unwrap_or("—".into()),
            ),
            (
                format!("CPU   {}", temperature(s.cpu_temp)),
                format!("GPU   {}", temperature(self.log.gpu(s).temp)),
            ),
            (
                task.map(|t| format!("Top CPU   {}", short(&t.name, 22)))
                    .unwrap_or_default(),
                task.map(|t| format!("{:.1}%", t.cpu)).unwrap_or_default(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 314. + j as f32 * 24.;
            label(f, 28., y, a, 13.5, WH);
            end(f, 408., y, b, 13.5, if j == 0 { GN } else { WH });
        }
    }
}
