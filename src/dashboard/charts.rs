use super::*;

pub(super) const TERMS: [&str; 4] = ["10s", "1m", "5m", "15m"];
pub(super) fn short(s: &str, max: usize) -> String {
    let mut n = 0;
    for (i, ch) in s.char_indices() {
        n += if ch.is_ascii() { 1 } else { 2 };
        if n > max {
            return format!("{}…", &s[..i]);
        }
    }
    s.to_string()
}
pub(super) fn temperature(v: Option<f32>) -> String {
    v.map(|t| format!("{t:.0} °C")).unwrap_or("—".into())
}
fn measured(value: Option<u64>, format: fn(u64) -> String) -> String {
    value.map(format).unwrap_or_else(|| "—".into())
}
impl App {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn trace(
        &self,
        f: &mut Frame,
        b: Rect,
        end: u64,
        span: u64,
        metric: impl Fn(&Sample) -> Option<f32>,
        col: u32,
        alpha: f32,
        weight: f32,
    ) {
        let path = Path::new(|path| {
            let mut prev = None;
            for s in self.log.range(end, span) {
                let Some(value) = metric(s).filter(|v| v.is_finite()) else {
                    prev = None;
                    continue;
                };
                let x = b.x + b.width * (1. - (end - s.ms) as f32 / span as f32);
                let y = b.y + b.height * (1. - value.clamp(0., 100.) / 100.);
                if !s.gap_before && prev.is_some_and(|t| s.ms - t <= self.log.max_gap) {
                    path.line_to(p(x, y))
                } else {
                    path.move_to(p(x, y))
                }
                prev = Some(s.ms);
            }
        });
        f.stroke(
            &path,
            Stroke::default()
                .with_width(weight)
                .with_color(c(col, alpha)),
        );
    }
    fn plot(&self, f: &mut Frame, b: Rect, i: usize, col: u32, v: View) {
        for j in 0..=3 {
            let y = b.y + b.height * j as f32 / 3.;
            line(f, p(b.x, y), p(b.x + b.width, y), WH, 0.025, 1.);
        }
        let factor = if i < 3 {
            1.
        } else {
            94. / self
                .log
                .range(v.end, MINUTE)
                .filter_map(|s| self.log.metric(s, i))
                .fold(1024., f32::max)
        };
        let focused = v
            .focus
            .filter(|&id| self.log.get(v.at).share(id, i).is_some());
        self.trace(
            f,
            b,
            v.end,
            MINUTE,
            |s| self.log.metric(s, i).map(|n| n * factor),
            col,
            if focused.is_some() { 0.43 } else { 1. },
            1.7,
        );
        if let Some(id) = focused {
            self.trace(
                f,
                b,
                v.end,
                MINUTE,
                |s| s.share(id, i).map(|n| n * factor),
                col,
                1.,
                1.8,
            );
        }
        let x = b.x + b.width * (1. - (v.end - v.at) as f32 / MINUTE as f32);
        if v.probing {
            line(f, p(x, b.y), p(x, b.y + b.height), WH, 0.6, 1.);
        }
        if let Some(val) = self.log.metric(self.log.get(v.at), i) {
            let q = p(x, b.y + b.height * (1. - val * factor / 100.));
            f.fill(
                &Path::circle(q, if v.probing { 4. } else { 2.6 }),
                c(if v.probing { WH } else { col }, 1.),
            );
            if v.probing {
                f.fill(&Path::circle(q, 2.), c(col, 1.));
            }
        }
    }
    fn interpolate(
        &self,
        v: View,
        current: f32,
        read: impl FnOnce(&Sample) -> Option<f32>,
    ) -> Load {
        let Some(t) = self
            .tween
            .filter(|_| !v.probing && self.motion && !self.paused)
        else {
            return Load::between(current, current, 1.);
        };
        let previous = self.log.get(self.log.step(v.at, false));
        if self.log.get(v.at).gap_before || v.at - previous.ms > self.log.max_gap {
            return Load::between(current, current, 1.);
        }
        let before = read(previous).unwrap_or(current);
        let a = (t.elapsed().as_secs_f32() / 0.28).min(1.);
        Load::between(before, current, a * a * (3. - 2. * a))
    }
    pub(super) fn animated(&self, v: View, i: usize) -> Option<Load> {
        let value = self.log.metric(self.log.get(v.at), i)?;
        Some(self.interpolate(v, value, |s| self.log.metric(s, i)))
    }
    fn thermometer(&self, f: &mut Frame, b: Rect, v: View, index: usize, value: f32) -> f32 {
        let load = self.interpolate(v, value, |s| s.threads.get(index).copied());
        track(f, b, load.percent, load.color);
        load.percent.round()
    }
    pub(super) fn avg(&self, at: u64, i: usize, j: usize) -> String {
        self.log
            .mean(at, i, PERIODS[j])
            .map(|m| format!("{m:.0}%"))
            .unwrap_or("—".into())
    }
    pub(super) fn draw_gauges(&self, f: &mut Frame, v: View) {
        let s = self.log.get(v.at);
        let gpu = self.log.gpu(s);
        for (k, &i) in self.cards.iter().enumerate() {
            let b = self.card(k);
            let x = b.x;
            let y = b.y;
            let right = x + b.width - 20.;
            let col = pressure_color(COLORS[i], self.log.metric(s, i).unwrap_or(0.));
            if self.log.high(v.at, i) {
                glow(f, r(x + 3., y + 3., b.width - 6., b.height - 6.), col);
            }
            panel(f, b, col, self.edit || self.detail == Some(i));
            dial(f, x + 75., y + 67., 50., self.animated(v, i), NAMES[i]);
            let caption = match i {
                0 => {
                    let cores = s
                        .physical
                        .map(|n| format!("{n} cores"))
                        .unwrap_or_else(|| format!("{} threads", s.threads.len()));
                    if s.mhz > 0 {
                        format!("{cores} · {:.1} GHz", s.mhz as f32 / 1000.)
                    } else {
                        cores
                    }
                }
                1 => format!(
                    "{:.1} of {:.1} GiB",
                    s.used as f64 / 1073741824.,
                    s.total as f64 / 1073741824.
                ),
                _ => {
                    if !s.other_gpus.is_empty() {
                        self.log.position(s).map_or_else(
                            || "GPU unavailable".into(),
                            |n| format!("{}  ·  {}", n + 1, short(&gpu.name, 14)),
                        )
                    } else if let Some((_, total)) = gpu.vram {
                        format!("{} VRAM", bytes(total))
                    } else if gpu.name.is_empty() {
                        "GPU unavailable".into()
                    } else {
                        short(&gpu.name, 20)
                    }
                }
            };
            text(f, x + 155., y + 21., caption, 14., WH, H::Left, true);
            end(
                f,
                right,
                y + 21.,
                if v.probing {
                    format!("−{:.1}s", (self.log.last() - v.at) as f32 / 1000.)
                } else {
                    "60s".into()
                },
                12.,
                MUT,
            );
            self.plot(f, Self::gauge_plot(b), i, col, v);
            let hint = if let Some(key) = v.focus {
                match (i, s.find(key)) {
                    (0, Some(_)) => {
                        format!("{:.1}% of system", s.share(key, 0).unwrap_or_default())
                    }
                    (1, Some(task)) => bytes(task.memory),
                    (2, _) => "System GPU".into(),
                    _ => "No sample".into(),
                }
            } else {
                match i {
                    0 => match self.log.mean(v.at, 0, MINUTE) {
                        Some(m) if (s.cpu - m).abs() > 10. => format!("{:+.0} pp vs 1m", s.cpu - m),
                        _ => temperature(s.cpu_temp),
                    },
                    1 => {
                        if s.pressure.as_deref().is_some_and(|v| v != "normal") {
                            "Memory pressure".into()
                        } else if s.ram > 78.
                            && self
                                .log
                                .mean(v.at, 1, 10_000)
                                .is_some_and(|m| s.ram > m + 3.)
                        {
                            "Usage rising".into()
                        } else {
                            format!("Swap {}", bytes(s.swap[0]))
                        }
                    }
                    _ => temperature(gpu.temp),
                }
            };
            label(
                f,
                x + 155.,
                y + 111.,
                hint,
                12.5,
                if v.focus.is_some() { col } else { MUT },
            );
            let peak = self
                .log
                .range(v.end, MINUTE)
                .filter_map(|s| self.log.metric(s, i))
                .max_by(f32::total_cmp);
            let val = if v.probing {
                self.log.metric(s, i).map(|n| format!("{n:.1}%"))
            } else {
                peak.map(|n| format!("Peak {n:.0}%"))
            };
            end(f, right, y + 111., val.unwrap_or("—".into()), 12.5, col);
            line(f, p(x + 18., y + 126.), p(right, y + 126.), WH, 0.036, 1.);
            label(f, x + 18., y + 142., "Avg", 12.5, MUT);
            let w = (b.width - 68.) / 4.;
            for (j, term) in TERMS.iter().enumerate() {
                let a = x + 64. + j as f32 * w;
                label(f, a, y + 142., term, 12., MUT);
                end(f, a + w - 15., y + 142., self.avg(v.at, i, j), 13., WH);
            }
        }
    }
    pub(super) fn tiles(&self, f: &mut Frame, v: View) {
        let s = self.log.get(v.at);
        let gpu = self.log.gpu(s);
        for (slot, &i) in self.tiles.iter().enumerate() {
            let b = self.tile(slot);
            let x = b.x + 16.;
            let y = b.y;
            let w = b.width - 32.;
            let right = x + w;
            panel(f, b, CY, self.edit);
            title(
                f,
                x,
                y + 25.,
                if i == 1 && s.battery.is_some() && w < 244. {
                    "Thermals"
                } else {
                    ["CPU threads", "Thermals & power", "Network  ›", "Storage"][i]
                },
            );
            match i {
                0 => {
                    let cap = self.thread_capacity(b);
                    let offset = self.thread_offset.min(s.threads.len().saturating_sub(cap));
                    let rows = self.thread_rows(b);
                    let tall = b.y == TOP;
                    let step = (b.height - 48.) / rows as f32;
                    let width = if tall { w } else { (w - 16.) / 2. };
                    let tag = if s.threads.len() > cap {
                        format!("{}–{} / {}", offset + 1, offset + cap, s.threads.len())
                    } else {
                        format!("{}", s.threads.len())
                    };
                    end(f, right, y + 25., tag, 12., MUT);
                    for (j, &val) in s.threads.iter().skip(offset).take(cap).enumerate() {
                        let idx = j + offset;
                        let a = x + (j / rows) as f32 * (width + 16.);
                        let h = y + 42. + (j % rows) as f32 * step + step / 2.;
                        let col = pressure_color(CY, val);
                        if tall && j % 2 == 0 {
                            line(
                                f,
                                p(x, h - step / 2.),
                                p(right, h - step / 2.),
                                WH,
                                0.05,
                                1.,
                            );
                            line(
                                f,
                                p(x - 7., h - 6.),
                                p(x - 7., h + step + 6.),
                                CY,
                                0.28,
                                1.5,
                            );
                        }
                        let (chart, bar) = self.thread_graphs(b, j);
                        label(f, a, h, format!("{idx:02}"), 12., MUT);
                        self.trace(
                            f,
                            chart,
                            v.end,
                            MINUTE,
                            |s| s.threads.get(idx).copied(),
                            col,
                            0.6,
                            1.25,
                        );
                        let val = self.thermometer(f, bar, v, idx, val);
                        if v.probing {
                            let xx = chart.x
                                + chart.width * (1. - (v.end - v.at) as f32 / MINUTE as f32);
                            line(
                                f,
                                p(xx, chart.y),
                                p(xx, chart.y + chart.height),
                                WH,
                                0.85,
                                1.,
                            );
                        }
                        end(f, a + width, h, format!("{val:.0}%"), 12.5, WH);
                    }
                }
                1 => {
                    if let Some(battery) = s.battery {
                        let suffix = if battery.charging { " +" } else { "" };
                        let caption = if w >= 266. || (194. ..244.).contains(&w) {
                            "Battery "
                        } else {
                            "Bat "
                        };
                        end(
                            f,
                            right,
                            y + 25.,
                            format!("{caption}{}%{suffix}", battery.percent),
                            12.,
                            MUT,
                        );
                    }
                    let rows = [
                        if s.cpu_temp.is_none() && s.system_temp.is_some() {
                            ("System", s.system_temp, "°C", 100.)
                        } else {
                            ("CPU", s.cpu_temp, "°C", 100.)
                        },
                        ("GPU", gpu.temp, "°C", 100.),
                        ("Storage", s.disk_temp, "°C", 100.),
                        if let Some(fan) = gpu.fan_percent {
                            ("GPU fan", Some(fan as f32), "%", 100.)
                        } else {
                            ("GPU fan", gpu.fan.map(|n| n as f32), "rpm", 4000.)
                        },
                        ("GPU clock", gpu.clock.map(|n| n as f32), "MHz", 3000.),
                        ("GPU power", gpu.watts, "W", 300.),
                    ];
                    for (j, (name, val, unit, scale)) in rows.into_iter().enumerate() {
                        let h = y + 43. + (j as f32 + 0.5) * (b.height - 54.) / 6.;
                        let col = if v.focus.is_some() {
                            DIM
                        } else if j < 3 {
                            OR
                        } else {
                            GN
                        };
                        label(f, x, h, name, 13., if v.focus.is_some() { DIM } else { WH });
                        track(
                            f,
                            if w < 220. {
                                r(x, h + 22., w, 6.)
                            } else {
                                r(x + 88., h - 3., w - 173., 6.)
                            },
                            (val.unwrap_or(0.) * 100. / scale).min(100.),
                            col,
                        );
                        end(
                            f,
                            right,
                            h,
                            val.map(|n| format!("{n:.0} {unit}")).unwrap_or("—".into()),
                            12.5,
                            WH,
                        )
                    }
                }
                2 => {
                    let net = v
                        .focus
                        .map(|key| s.find(key).and_then(|task| task.net))
                        .unwrap_or(Some(s.network));
                    let surge = self.log.mean(v.at, 4, MINUTE).is_some_and(|m| {
                        s.network[1] > 3 * 1024 * 1024 && s.network[1] as f32 > 2. * m
                    });
                    end(
                        f,
                        right,
                        y + 25.,
                        if v.focus.is_some() {
                            "Process"
                        } else if surge {
                            "Upload surge"
                        } else {
                            "All interfaces"
                        },
                        12.,
                        if surge { OR } else { MUT },
                    );
                    for j in 0..2 {
                        let plot = Self::network_plot(b, j);
                        let h = plot.y - 14.;
                        let col = [GN, PU][j];
                        label(f, x, h, ["Download", "Upload"][j], 13., MUT);
                        text(
                            f,
                            right,
                            h,
                            measured(net.map(|n| n[j]), rate),
                            14.,
                            col,
                            H::Right,
                            true,
                        );
                        self.plot(f, plot, 3 + j, col, v);
                    }
                    if v.focus.is_some() {
                        label(
                            f,
                            x,
                            y + b.height - 18.,
                            if net.is_some() {
                                "Process traffic"
                            } else {
                                "No per-PID counters"
                            },
                            12.,
                            MUT,
                        )
                    } else {
                        label(
                            f,
                            x,
                            y + b.height - 18.,
                            format!("Received {}", bytes(s.totals[0])),
                            12.,
                            MUT,
                        );
                        if w > 245. {
                            end(
                                f,
                                right,
                                y + b.height - 18.,
                                format!("Sent {}", bytes(s.totals[1])),
                                12.,
                                MUT,
                            );
                        }
                    }
                }
                _ => {
                    let offset = self.disk_offset.min(s.disks.len().saturating_sub(3));
                    let tag = self
                        .log
                        .days_left(v.at)
                        .filter(|d| *d <= 90 && offset == 0)
                        .map(|d| format!("~{d}d to full"))
                        .unwrap_or_else(|| {
                            if s.disks.len() > 3 {
                                format!("{} volumes", s.disks.len())
                            } else {
                                String::new()
                            }
                        });
                    end(f, right, y + 25., tag, 12., MUT);
                    if s.disks.is_empty() {
                        label(f, x, y + 65., "No volume data", 13., MUT);
                    }
                    for (j, d) in s.disks.iter().skip(offset).take(3).enumerate() {
                        let h = y + 52. + j as f32 * (b.height - 80.) / 3.;
                        let name = if d.mount_point == "/" {
                            "System".into()
                        } else {
                            short(d.mount_point.trim_start_matches("/Volumes/"), 11)
                        };
                        label(f, x, h, name, 13.5, WH);
                        let free = format!("{} free", bytes(d.available_space));
                        if w < 220. {
                            end(f, right, h, format!("{:.0}%", d.usage_percent), 12., MUT);
                            label(f, x, h + 40., free, 12., MUT)
                        } else {
                            end(
                                f,
                                right,
                                h,
                                format!("{:.0}% · {free}", d.usage_percent),
                                12.,
                                MUT,
                            );
                        }
                        track(
                            f,
                            r(x, h + 14., w, 7.),
                            d.usage_percent,
                            pressure_color(PU, d.usage_percent),
                        );
                        if s.disks.len() == 1 && w >= 220. {
                            label(
                                f,
                                x,
                                h + 51.,
                                format!("{} used", bytes(d.used_space)),
                                12.,
                                MUT,
                            );
                            end(
                                f,
                                right,
                                h + 51.,
                                format!("{} total", bytes(d.total_space)),
                                12.,
                                WH,
                            );
                            label(f, x, h + 86., "File system", 13., MUT);
                            end(f, right, h + 86., d.fs_type.to_uppercase(), 12., WH);
                        }
                    }
                    let io = v
                        .focus
                        .map(|k| s.find(k).and_then(|p| p.io))
                        .unwrap_or(Some(s.io));
                    let col = if v.focus.is_some() { CY } else { WH };
                    line(
                        f,
                        p(x, y + b.height - 36.),
                        p(right, y + b.height - 36.),
                        WH,
                        0.04,
                        1.,
                    );
                    label(
                        f,
                        x,
                        y + b.height - if w < 225. { 58. } else { 18. },
                        format!("R {}", measured(io.map(|a| a[0]), rate)),
                        12.,
                        col,
                    );
                    end(
                        f,
                        right,
                        y + b.height - 18.,
                        format!("W {}", measured(io.map(|a| a[1]), rate)),
                        12.,
                        col,
                    );
                }
            }
        }
    }
    pub(super) fn details(&self, f: &mut Frame, v: View, i: usize) {
        let s = self.log.get(v.at);
        let gpu = self.log.gpu(s);
        let b = self.processes();
        let x = b.x + 20.;
        let right = b.x + b.width - 20.;
        let y = b.y;
        for (j, name) in LABELS.iter().enumerate() {
            button(f, self.tab(j), name, i == j);
        }
        button(f, self.close_tab(), "Close", false);
        let col = [CY, PU, GN, AQUA][i];
        let summary = match i {
            0 => format!(
                "{:.0}% busy   ·   {} threads   ·   {}",
                s.cpu,
                s.threads.len(),
                temperature(s.cpu_temp)
            ),
            1 => format!(
                "{} used   ·   {} available",
                bytes(s.used),
                bytes(s.available)
            ),
            2 => {
                if gpu.name.is_empty() {
                    "GPU unavailable".into()
                } else {
                    short(&gpu.name, 32)
                }
            }
            _ => format!("Down {}    Up {}", rate(s.network[0]), rate(s.network[1])),
        };
        text(f, x, y + 79., summary, 17., WH, H::Left, true);
        end(f, right, y + 79., format!("60s   {}", s.time), 12., col);
        self.plot(f, self.expanded_plot(), i, col, v);
        if i == 3 {
            self.plot(f, self.expanded_plot(), 4, PU, v);
        }
        let sub = match i {
            0 if s.cpu_clusters.is_some() => {
                let [fast, efficient] = s.cpu_clusters.unwrap_or_default();
                format!("{fast} performance + {efficient} efficiency cores   ·   Logical usage")
            }
            0 => s
                .physical
                .map(|n| format!("{n} physical cores   ·   Logical processor usage"))
                .unwrap_or("Logical processor usage".into()),
            1 => s
                .pressure
                .as_deref()
                .map(|p| format!("Memory pressure   ·   {p}"))
                .unwrap_or("Memory breakdown".into()),
            2 if !gpu.id.is_empty() => format!("GPU  ·  {}", short(&gpu.id, 32)),
            2 => "Graphics processor".into(),
            _ => "Traffic by process   ·   Download / Upload".into(),
        };
        text(f, x, y + 244., sub, 14., WH, H::Left, true);
        if let Some(area) = self.device_button() {
            let index = self
                .log
                .position(s)
                .map(|n| (n + 1).to_string())
                .unwrap_or_else(|| "—".into());
            button(
                f,
                area,
                &format!("U   Next   {index}/{}", s.other_gpus.len() + 1),
                false,
            );
        }
        if i == 0 {
            let count = s.threads.len().min(32);
            let cols = count.div_ceil(8).max(1);
            let rows = count.div_ceil(cols).max(1);
            let stride = (b.width - 32.) / cols as f32;
            for (j, &u) in s.threads.iter().take(count).enumerate() {
                let a = x + (j / rows) as f32 * stride;
                let h = y + 280. + (j % rows) as f32 * (b.height - 300.) / rows as f32;
                label(f, a, h, format!("{j:02}"), 12., MUT);
                let u = self.thermometer(f, r(a + 22., h - 3., stride - 82., 6.), v, j, u);
                end(f, a + stride - 19., h, format!("{u:.0}%"), 12., WH);
            }
        } else if i == 3 {
            let mut tasks: Vec<_> = s
                .tasks
                .iter()
                .filter_map(|p| p.net.map(|n| (&p.name, n)))
                .collect();
            tasks.sort_by_key(|v| std::cmp::Reverse(v.1[0].saturating_add(v.1[1])));
            let mut rows: Vec<_> = tasks
                .iter()
                .take(6)
                .map(|(name, n)| (short(name, 22), n[0], n[1]))
                .collect();
            if rows.is_empty() {
                label(
                    f,
                    x,
                    y + 274.,
                    "Per-process rates unavailable. Showing interfaces.",
                    13.,
                    MUT,
                );
                rows = s
                    .interfaces
                    .iter()
                    .take(5)
                    .map(|(n, d, u)| (short(n, 20), *d, *u))
                    .collect();
            }
            for (j, (name, down, up)) in rows.iter().enumerate() {
                let h = y + if tasks.is_empty() { 307. } else { 282. } + j as f32 * 34.;
                label(f, x, h, name, 13., WH);
                end(f, right - 142., h, rate(*down), 13., GN);
                end(f, right, h, rate(*up), 13., PU);
            }
        } else {
            let memory = |n: Option<u64>| {
                (
                    measured(n, bytes),
                    n.map(|n| n as f32 * 100. / s.total.max(1) as f32),
                )
            };
            let rows = if i == 1 {
                [
                    ("Physical memory", memory(Some(s.used))),
                    ("Wired", memory(s.wired)),
                    ("Compressed", memory(s.compressed)),
                    (
                        "Swap",
                        (
                            format!("{} / {}", bytes(s.swap[0]), bytes(s.swap[1])),
                            Some(s.swap[0] as f32 * 100. / s.swap[1].max(1) as f32),
                        ),
                    ),
                ]
            } else {
                [
                    (
                        "Utilization",
                        (
                            gpu.busy.map(|u| format!("{u:.0}%")).unwrap_or("—".into()),
                            gpu.busy,
                        ),
                    ),
                    ("Temperature", (temperature(gpu.temp), gpu.temp)),
                    (
                        "Core clock",
                        (
                            gpu.clock.map(|v| format!("{v} MHz")).unwrap_or("—".into()),
                            None,
                        ),
                    ),
                    if let Some(shared) = gpu.shared_bytes.filter(|_| gpu.vram.is_none()) {
                        ("System memory", (bytes(shared), None))
                    } else {
                        (
                            "VRAM",
                            gpu.vram
                                .map(|(u, t)| {
                                    (
                                        format!("{} / {}", bytes(u), bytes(t)),
                                        Some(u as f32 * 100. / t as f32),
                                    )
                                })
                                .unwrap_or(("—".into(), None)),
                        )
                    },
                ]
            };
            for (j, (name, (value, pct))) in rows.into_iter().enumerate() {
                let h = y + 286. + j as f32 * 50.;
                label(f, x, h, name, 14., WH);
                if let Some(v) = pct {
                    track(f, r(x + 135., h - 3., b.width - 370., 6.), v.min(100.), col);
                }
                end(f, right, h, value, 13., WH)
            }
        }
    }
}
