//! Column drawing, trends and sorting use the same optional values.
use super::*;
use charts::short;
use controls::{column, LABELS, ROW};
use draw::rule;
use std::cmp::Ordering;

const MIB: f32 = 1_048_576.;
fn rate_label(value: f32) -> String {
    let n = value / MIB;
    if n > 0. && n < 0.1 {
        "<0.1".into()
    } else if n >= 1_000_000. {
        format!("{n:.1e}")
    } else {
        format!("{n:.1}")
    }
}
fn free_label(free: u64) -> String {
    if free >= 1024_u64.pow(5) {
        format!("{:.1} PiB", free as f64 / 1024_u64.pow(5) as f64)
    } else if free >= 1024_u64.pow(3) && free < 1024_u64.pow(4) {
        format!("{:.0} GiB", free as f64 / 1024_u64.pow(3) as f64)
    } else {
        bytes(free)
    }
}
fn cell(size: Size, i: usize) -> Rect {
    let b = column(size, i);
    let pad = if i == 0 { 0. } else { 13. };
    r(
        b.x + pad,
        b.y,
        b.width - pad - if i < 8 { 13. } else { 0. },
        b.height,
    )
}

impl Network {
    pub(super) fn ordered(&self, now: Instant) -> Vec<&Row> {
        let mut rows: Vec<_> = self.rows.iter().collect();
        let Some(sort) = self.sort else { return rows };
        rows.sort_by(|a, b| {
            let cmp = if sort == 0 {
                a.host
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.host.name.to_ascii_lowercase())
            } else {
                let value = |r: &Row| r.latest(now).and_then(|s| s.values()[sort - 1]);
                match (value(a), value(b)) {
                    (Some(a), Some(b)) => a.total_cmp(&b),
                    (Some(_), None) => return Ordering::Less,
                    (None, Some(_)) => return Ordering::Greater,
                    (None, None) => return Ordering::Equal,
                }
            };
            if self.descending {
                cmp.reverse()
            } else {
                cmp
            }
        });
        rows
    }
    pub(super) fn draw_board(&self, f: &mut Frame, size: Size) {
        let now = Instant::now();
        let right = size.width - 34.;
        let rows = self.ordered(now);
        let (count, n) = self.pages(size);
        let height = 85. + ROW * count.saturating_sub(self.offset).min(n).max(1) as f32 + 14.;
        f.fill(
            &shape(r(16., 68., size.width - 32., height), 10.),
            c(0x191b1e, 1.),
        );
        title(f, 34., 95., "Machines");
        let mut counts = Vec::new();
        for (status, name) in [
            (Status::Online, "online"),
            (Status::Waiting, "waiting"),
            (Status::Stale, "stale"),
            (Status::Offline, "offline"),
            (Status::Paused, "paused"),
        ] {
            let n = rows.iter().filter(|r| r.status(now) == status).count();
            if n > 0 {
                counts.push(format!("{n} {name}"))
            }
        }
        label(f, 129., 95., counts.join("  ·  "), 12., MUT);
        end(
            f,
            right - 236.,
            95.,
            "Select a column to sort   ·   Network rates in MiB/s",
            13.,
            MUT,
        );
        for (i, heading) in LABELS.iter().enumerate() {
            let b = cell(size, i);
            let selected = self.sort == Some(i);
            let suffix = if !selected {
                ""
            } else if self.descending {
                " ↓"
            } else {
                " ↑"
            };
            text(
                f,
                if i == 0 { b.x } else { b.x + b.width },
                135.,
                format!("{heading}{suffix}"),
                13.,
                if selected { WH } else { MUT },
                if i == 0 { H::Left } else { H::Right },
                true,
            );
        }
        rule(f, 34., right, 153.);
        let net_max = if self.trends {
            rows.iter()
                .flat_map(|row| row.samples.iter())
                .filter(|(t, _)| now.saturating_duration_since(*t) <= Duration::from_secs(60))
                .filter_map(|(_, s)| s.network)
                .flatten()
                .map(|v| v as f32)
                .fold(MIB, f32::max)
        } else {
            MIB
        };
        for (j, row) in rows.iter().skip(self.offset).take(n).enumerate() {
            let top = 153. + ROW * j as f32;
            if j > 0 {
                rule(f, 34., right, top)
            }
            let status = row.status(now);
            let (tag, col) = match status {
                Status::Online => ("", GN),
                Status::Stale => ("Stale", OR),
                Status::Waiting => ("Waiting", PU),
                Status::Offline => match row.issue {
                    Some(lan::ReadError::CheckPairing) => ("Check pairing", OR),
                    Some(lan::ReadError::Incompatible) => ("Check version", OR),
                    _ => ("Offline", MUT),
                },
                Status::Paused => ("Paused", OR),
            };
            f.fill(
                &Path::circle(p(37.5, top + 28.), 3.5),
                c(col, if status == Status::Offline { 0.65 } else { 1. }),
            );
            let sub = [
                row.host.os.as_str(),
                if row.local { "This device" } else { "" },
                tag,
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
            let name = if row.host.name.contains(['W', 'M']) {
                short(&row.host.name, 12)
            } else {
                short(&row.host.name, 17)
            };
            label(
                f,
                50.,
                top + 27.,
                name,
                15.,
                if status == Status::Offline { MUT } else { WH },
            );
            label(
                f,
                50.,
                top + 47.,
                sub,
                12.,
                if col == OR { OR } else { MUT },
            );
            let current = row.latest(now);
            let vals = current.unwrap_or_default().values();
            for (k, value) in vals.into_iter().enumerate() {
                let b = cell(size, k + 1);
                let x = b.x + b.width;
                let Some(v) = value else {
                    end(f, x, top + 32., "—", 14., MUT);
                    continue;
                };
                let load = Load::between(v, v, 1.).color;
                let (s, col, stroke, max) = match k {
                    3 | 4 => (format!("{v:.0} °C"), WH, OR, 150.),
                    6 => (rate_label(v), PU, PU, net_max),
                    7 => (rate_label(v), GN, GN, net_max),
                    _ => (format!("{v:.0}%"), WH, load, 100.),
                };
                let y = top + if self.trends { 21. } else { 29. };
                if k == 0 {
                    if let Some(pressure) = current.and_then(|s| s.pressure) {
                        let (word, ink) = match pressure {
                            Pressure::Normal => ("Normal", GN),
                            Pressure::Warning => ("Warning", OR),
                            Pressure::Critical => ("Critical", RED),
                        };
                        label(f, b.x, y, word, 12., ink);
                    }
                } else if k == 5 {
                    if let Some(storage) = current.and_then(|s| s.storage) {
                        label(
                            f,
                            b.x,
                            y,
                            format!("{} free", free_label(storage.free)),
                            12.,
                            MUT,
                        )
                    }
                }
                end(f, x, y, s, 15., col);
                if self.trends {
                    row.trace(f, r(b.x, top + 36., b.width, 22.), k, now, max, stroke);
                } else if matches!(k, 0..=2 | 5) {
                    track(f, r(b.x, top + 48., b.width, 4.), v, load);
                }
            }
        }
        let below = 68. + height + 23.;
        label(
            f,
            18.,
            below,
            "Storage shows the fullest drive    ·    —   Unavailable",
            13.,
            MUT,
        );
        end(
            f,
            size.width - 18.,
            below,
            "RAM shows usage and, where available, memory pressure.",
            13.,
            MUT,
        );
        if self.rows.len() == 1 {
            center(
                f,
                size.width / 2.,
                (below + size.height - 95.) / 2. - 14.,
                "Monitor another computer",
                17.,
                WH,
            );
            center(
                f,
                size.width / 2.,
                (below + size.height - 95.) / 2. + 16.,
                "Turn on Sharing in RustTop there, then choose Add machine here.",
                14.,
                MUT,
            );
        }
    }
}
