//! Contextual Spike Detective drawer rendered in place of the process table.
use super::charts::short;
use super::evidence::Evidence;
use super::*;

const MAX_ROWS: usize = 5;
const CLOSE_HIT: usize = 5;
const PAD_X: f32 = 18.;
const HEADER_Y: f32 = 14.;
const SUMMARY_TOP: f32 = 54.;
const SUMMARY_H: f32 = 78.;
const CHURN_Y: f32 = 152.;
const TABLE_HEADER_Y: f32 = 182.;
const ROWS_TOP: f32 = 200.;
const ROW_STRIDE: f32 = 44.;
const FOOTER_H: f32 = 34.;

pub(super) fn close_rect(b: Rect) -> Rect {
    r(b.x + b.width - 96., b.y + HEADER_Y, 80., 30.)
}

fn row_rect(b: Rect, index: usize) -> Rect {
    r(
        b.x + 10.,
        b.y + ROWS_TOP + index as f32 * ROW_STRIDE,
        b.width - 20.,
        ROW_STRIDE - 4.,
    )
}

fn kind_meta(kind: usize) -> (&'static str, u32) {
    match kind {
        0 => ("CPU SPIKE", CY),
        1 => ("RAM SPIKE", PU),
        _ => ("SPIKE", OR),
    }
}

fn format_pp(value: f64) -> String {
    if value != 0. && value.abs() < 0.05 {
        return if value > 0. { "+<0.1pp" } else { "-<0.1pp" }.into();
    }
    let sign = if value >= 0.05 {
        "+"
    } else if value <= -0.05 {
        "-"
    } else {
        ""
    };
    let mag = value.abs();
    if (mag - mag.round()).abs() < 0.05 {
        format!("{sign}{:.0}pp", mag.round())
    } else {
        format!("{sign}{mag:.1}pp")
    }
}

fn format_cpu_value(value: f64) -> String {
    let mag = value.max(0.);
    if (mag - mag.round()).abs() < 0.05 {
        format!("{:.0}%", mag.round())
    } else {
        format!("{mag:.1}%")
    }
}

fn format_ram_delta(delta: f64) -> String {
    let sign = if delta > 0.5 {
        "+"
    } else if delta < -0.5 {
        "-"
    } else {
        ""
    };
    format!("{sign}{}", bytes(delta.abs().round() as u64))
}

fn format_span(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        let secs = ms as f64 / 1_000.;
        if (secs - secs.round()).abs() < 0.05 {
            format!("{}s", secs.round() as u64)
        } else {
            format!("{secs:.1}s")
        }
    } else {
        let total_secs = (ms + 500) / 1_000;
        if total_secs == 60 {
            "60s".to_string()
        } else if total_secs.is_multiple_of(60) {
            format!("{}m", total_secs / 60)
        } else {
            format!("{}m {}s", total_secs / 60, total_secs % 60)
        }
    }
}

fn format_value(kind: usize, value: f64) -> String {
    if kind == 1 {
        bytes(value.max(0.).round() as u64)
    } else {
        format_cpu_value(value)
    }
}

fn format_delta(kind: usize, delta: f64) -> String {
    if kind == 1 {
        format_ram_delta(delta)
    } else {
        format_pp(delta)
    }
}

fn summary_headline(e: &Evidence) -> String {
    match e.baseline {
        Some(base) => format!("{:.0}% → {:.0}%", base.round(), e.value.round()),
        None => "Insufficient history".to_string(),
    }
}

fn summary_subline(e: &Evidence) -> String {
    let sustained = format_span(e.fired_ms.saturating_sub(e.onset_ms));
    match e.baseline {
        Some(_) if e.kind == 1 => format!(
            "Threshold ≥ {:.0}%  ·  Sustained {sustained}  ·  vs previous reading",
            e.threshold
        ),
        Some(_) => {
            let prior = format_span(e.baseline_ms);
            format!(
                "Threshold ≥ {:.0}%  ·  Sustained {sustained}  ·  vs {prior} prior",
                e.threshold
            )
        }
        None => format!(
            "{:.0}% now  ·  Threshold ≥ {:.0}%  ·  Sustained {sustained}",
            e.value, e.threshold
        ),
    }
}

fn churn_text(e: &Evidence) -> String {
    if e.baseline.is_none() {
        "Starts and exits unavailable".to_string()
    } else if e.incomplete > 0 {
        format!(
            "+{} started · {} exited · {} incomplete",
            e.started, e.exited, e.incomplete
        )
    } else if e.started == 0 && e.exited == 0 {
        "No processes started or exited".to_string()
    } else {
        format!("+{} started  ·  {} exited", e.started, e.exited)
    }
}

fn newcomer_text(e: &Evidence) -> Option<String> {
    e.baseline?;
    let (name, amount) = e.newcomer.as_ref()?;
    let formatted = format_value(e.kind, *amount);
    let when = if e.kind == 0 && e.newcomer_at_marker {
        " at marker"
    } else {
        ""
    };
    Some(format!(
        "New · {} ({formatted}{when})",
        short(name, if when.is_empty() { 16 } else { 10 })
    ))
}

impl App {
    pub(super) fn drawer_hit(&self, q: Point, e: &Evidence) -> Option<usize> {
        let b = self.processes();
        if close_rect(b).contains(q) {
            return Some(CLOSE_HIT);
        }
        let count = e.rows.len().min(MAX_ROWS);
        (0..count).find(|&i| row_rect(b, i).contains(q))
    }

    pub(super) fn draw_drawer(&self, f: &mut Frame, e: &Evidence, hover: Option<Point>) {
        let b = self.processes();
        let (badge, accent) = kind_meta(e.kind);
        let left = b.x + PAD_X;
        let right = b.x + b.width - PAD_X;

        // Subtle accent outline distinguishes the contextual drawer from the live process table.
        f.stroke(
            &shape(b, 10.),
            Stroke::default()
                .with_width(1.2)
                .with_color(c(accent, 0.35)),
        );

        // Header: kind badge, title, timestamp, and close button.
        let header_cy = b.y + HEADER_Y + 15.;
        let pill = r(left, b.y + HEADER_Y + 3., 88., 24.);
        f.fill(&shape(pill, 6.), c(accent, 0.16));
        f.stroke(
            &shape(pill, 6.),
            Stroke::default().with_width(1.).with_color(c(accent, 0.45)),
        );
        center(f, pill.center_x(), pill.center_y(), badge, 11.5, accent);
        let preview = match &self.tool {
            Some(tools::Tool::Report(preview)) => Some(preview),
            _ => None,
        };
        title(
            f,
            pill.x + pill.width + 12.,
            header_cy,
            if preview.is_some() {
                "Report preview"
            } else {
                "What changed?"
            },
        );

        let fired_time = if let Some(preview) = preview {
            preview.time.clone()
        } else if self.log.data.is_empty() {
            "—".to_string()
        } else {
            self.log.get(e.fired_ms).time.clone()
        };
        let close = close_rect(b);
        let edge = if preview.is_some() {
            close.x
        } else {
            let export = tools::export_button(b);
            button(f, export, "X   Export", false);
            export.x
        };
        end(f, edge - 14., header_cy, fired_time, 12.5, MUT);

        let close_hovered = hover.is_some_and(|q| close.contains(q));
        f.fill(
            &shape(close, 6.),
            c(if close_hovered { 0x383b3f } else { 0x2b2d2e }, 1.),
        );
        if close_hovered {
            f.stroke(
                &shape(close, 6.),
                Stroke::default().with_width(1.).with_color(c(WH, 0.35)),
            );
        }
        center(f, close.center_x(), close.center_y(), "Close", 13., WH);

        // Summary card: system-level transition or Insufficient history.
        let card = r(left, b.y + SUMMARY_TOP, b.width - PAD_X * 2., SUMMARY_H);
        f.fill(&shape(card, 8.), c(0x121416, 1.));
        f.stroke(
            &shape(card, 8.),
            Stroke::default().with_width(1.).with_color(c(WH, 0.06)),
        );

        let headline = summary_headline(e);
        let headline_col = if e.baseline.is_some() { WH } else { OR };
        text(
            f,
            card.x + 14.,
            card.y + 25.,
            headline,
            19.,
            headline_col,
            H::Left,
            true,
        );

        if let Some(base) = e.baseline {
            let delta_sys = (e.value - base) as f64;
            let delta_col = if delta_sys > 0. { RED } else { GN };
            let delta_pill = r(card.x + 150., card.y + 13., 66., 24.);
            f.fill(&shape(delta_pill, 6.), c(delta_col, 0.16));
            center(
                f,
                delta_pill.center_x(),
                delta_pill.center_y(),
                format_pp(delta_sys),
                12.,
                delta_col,
            );

            // Inline baseline -> peak bar on the right side of the summary card.
            let bar_w = (card.width - 260.).clamp(80., 190.);
            let bar = r(card.x + card.width - bar_w - 14., card.y + 21., bar_w, 8.);
            f.fill(&shape(bar, 4.), c(0x282b2e, 1.));
            let base_w = (bar.width * base.clamp(0., 100.) / 100.).max(0.);
            let val_w = (bar.width * e.value.clamp(0., 100.) / 100.).max(4.);
            f.fill(
                &shape(r(bar.x, bar.y, val_w, bar.height), 4.),
                c(accent, 0.9),
            );
            if base_w > 0. {
                f.fill(
                    &shape(r(bar.x, bar.y, base_w.min(val_w), bar.height), 4.),
                    c(WH, 0.28),
                );
            }
            let thresh_x = bar.x + bar.width * e.threshold.clamp(0., 100.) / 100.;
            line(
                f,
                p(thresh_x, bar.y - 3.),
                p(thresh_x, bar.y + bar.height + 3.),
                OR,
                0.9,
                1.5,
            );
        }

        label(f, card.x + 14., card.y + 54., summary_subline(e), 12.5, MUT);

        // Process churn & newcomer metadata strip.
        let churn = churn_text(e);
        let newcomer = newcomer_text(e);
        let stagger = if newcomer.as_ref().is_some_and(|n| {
            ((churn.chars().count() + n.chars().count()) as f32) * 8.5 > right - left - 18.
        }) {
            9.
        } else {
            0.
        };
        label(f, left, b.y + CHURN_Y - stagger, churn, 12.5, MUT);
        if let Some(newcomer) = newcomer {
            end(f, right, b.y + CHURN_Y + stagger, newcomer, 12.5, AQUA);
        }

        // Top-5 change table headers.
        let col_name = left + 26.;
        let col_pid = right;
        // Keep room for ten-digit process IDs and the widest signed MiB value.
        let pid_chars = e
            .rows
            .iter()
            .map(|row| row.key.0.to_string().len())
            .max()
            .unwrap_or(0)
            .max(6);
        let col_delta = col_pid - (pid_chars as f32 * 8. + 12.);
        let col_after = col_delta - if e.kind == 1 { 104. } else { 80. };
        let col_before = col_after - if e.kind == 1 { 94. } else { 76. };

        let hdr_y = b.y + TABLE_HEADER_Y;
        text(f, col_name, hdr_y, "Process", 12., MUT, H::Left, true);
        text(f, col_before, hdr_y, "Before", 12., MUT, H::Right, true);
        text(f, col_after, hdr_y, "After", 12., MUT, H::Right, true);
        text(f, col_delta, hdr_y, "Delta", 12., accent, H::Right, true);
        text(f, col_pid, hdr_y, "PID", 12., MUT, H::Right, true);
        line(
            f,
            p(left, b.y + ROWS_TOP - 4.),
            p(right, b.y + ROWS_TOP - 4.),
            WH,
            0.05,
            1.,
        );

        // Rows (up to 5).
        let rows = &e.rows[..e.rows.len().min(MAX_ROWS)];
        if rows.is_empty() {
            let empty_msg = if e.baseline.is_none() {
                "No earlier readings were available for this event."
            } else {
                "No comparable processes showed an increase."
            };
            center(
                f,
                b.center_x(),
                b.y + ROWS_TOP + ROW_STRIDE * 2.,
                empty_msg,
                13.5,
                MUT,
            );
        } else {
            let max_delta = rows
                .iter()
                .map(|row| row.delta.abs())
                .fold(0.0_f64, f64::max)
                .max(1e-6);
            let name_chars =
                ((col_before - col_name - if e.kind == 1 { 104. } else { 74. }) / 9.) as usize;

            for (i, row) in rows.iter().enumerate() {
                let rr = row_rect(b, i);
                let is_selected = self.selected == Some(row.key);
                let is_hovered = hover.is_some_and(|q| rr.contains(q));

                if is_selected {
                    f.fill(&shape(rr, 7.), c(CY, 0.20));
                    f.stroke(
                        &shape(rr, 7.),
                        Stroke::default().with_width(1.1).with_color(c(CY, 0.55)),
                    );
                    f.fill(
                        &shape(r(rr.x + 2., rr.y + 6., 3.5, rr.height - 12.), 2.),
                        c(CY, 1.),
                    );
                } else if is_hovered {
                    f.fill(&shape(rr, 7.), c(WH, 0.06));
                } else if i > 0 {
                    line(f, p(left, rr.y - 2.), p(right, rr.y - 2.), WH, 0.035, 1.);
                }

                let text_y = rr.y + 15.;
                let rank = r(left, text_y - 9., 18., 18.);
                f.fill(
                    &shape(rank, 4.),
                    c(if is_selected { CY } else { 0x26292c }, 1.),
                );
                center(
                    f,
                    rank.center_x(),
                    rank.center_y(),
                    i + 1,
                    11.,
                    if is_selected { 0x101011 } else { MUT },
                );

                text(
                    f,
                    col_name,
                    text_y,
                    short(&row.name, name_chars.clamp(12, 28)),
                    13.5,
                    WH,
                    H::Left,
                    is_selected,
                );
                end(
                    f,
                    col_before,
                    text_y,
                    format_value(e.kind, row.before),
                    12.5,
                    MUT,
                );
                end(
                    f,
                    col_after,
                    text_y,
                    format_value(e.kind, row.after),
                    12.5,
                    WH,
                );
                let delta_col = if row.delta > 0. {
                    if e.kind == 0 {
                        CY
                    } else {
                        PU
                    }
                } else if row.delta < 0. {
                    GN
                } else {
                    MUT
                };
                text(
                    f,
                    col_delta,
                    text_y,
                    format_delta(e.kind, row.delta),
                    13.,
                    delta_col,
                    H::Right,
                    true,
                );
                end(f, col_pid, text_y, row.key.0, 12.5, MUT);

                // Inline relative contribution bar for quick visual comparison.
                let bar_y = rr.y + rr.height - 8.;
                let bar_w = (right - col_name).max(40.);
                let fill_w = (bar_w * (row.delta.abs() / max_delta) as f32).clamp(3., bar_w);
                f.fill(
                    &shape(r(col_name, bar_y, bar_w, 3.5), 1.75),
                    c(0x282b2e, 1.),
                );
                f.fill(
                    &shape(r(col_name, bar_y, fill_w, 3.5), 1.75),
                    c(delta_col, if is_selected { 1. } else { 0.8 }),
                );
            }
        }

        if let Some(preview) = preview {
            self.report_footer(f, preview);
            return;
        }

        // Accessible keyboard hint footer.
        let footer_y = b.y + b.height - FOOTER_H;
        line(f, p(left, footer_y), p(right, footer_y), WH, 0.05, 1.);
        let hint_cy = footer_y + FOOTER_H / 2.;
        let hint = if let Some(key) = self.selected {
            format!(
                "PID {} selected  ·  ↑/↓ change  ·  Esc close  ·  L live",
                key.0
            )
        } else {
            "Click or ↑/↓ select process  ·  Esc close  ·  L live".to_string()
        };
        label(f, left, hint_cy, hint, 12., MUT);
    }
}

#[cfg(test)]
mod tests {
    use super::super::evidence::Change;
    use super::*;
    use crate::config::RustTopConfig;
    use clap::Parser;

    fn test_app() -> App {
        let cli = Cli::parse_from(["rust_top"]);
        let runtime = RuntimeOptions::from_config_and_cli(RustTopConfig::default(), &cli, None);
        App::new(&runtime, &cli)
    }

    fn cpu_fixture() -> Evidence {
        Evidence {
            kind: 0,
            onset_ms: 68_000,
            fired_ms: 70_000,
            threshold: 90.,
            baseline_ms: 60_000,
            baseline: Some(24.),
            value: 96.,
            rows: vec![
                Change {
                    key: (4242, 100),
                    name: Arc::from("Xcode"),
                    before: 4.0,
                    after: 42.0,
                    delta: 38.0,
                },
                Change {
                    key: (5151, 200),
                    name: Arc::from("swift-frontend"),
                    before: 2.0,
                    after: 21.5,
                    delta: 19.5,
                },
            ],
            started: 3,
            exited: 1,
            incomplete: 0,
            newcomer: Some((Arc::from("Xcode"), 38.0)),
            newcomer_at_marker: false,
        }
    }

    #[test]
    fn drawer_hit_maps_rows_and_close_button() {
        let a = test_app();
        let e = cpu_fixture();
        let b = a.processes();

        assert_eq!(a.drawer_hit(close_rect(b).center(), &e), Some(5));
        assert_eq!(a.drawer_hit(row_rect(b, 0).center(), &e), Some(0));
        assert_eq!(a.drawer_hit(row_rect(b, 1).center(), &e), Some(1));
        assert_eq!(a.drawer_hit(row_rect(b, 2).center(), &e), None);
        assert_eq!(a.drawer_hit(p(b.x - 10., b.y - 10.), &e), None);
    }

    #[test]
    fn drawer_hit_caps_at_five_rows() {
        let a = test_app();
        let mut e = cpu_fixture();
        e.rows = (0..7)
            .map(|i| Change {
                key: (1000 + i as u32, 1),
                name: Arc::from(format!("proc-{i}")),
                before: 0.,
                after: 10.,
                delta: 10.,
            })
            .collect();
        let b = a.processes();

        for i in 0..5 {
            assert_eq!(a.drawer_hit(row_rect(b, i).center(), &e), Some(i));
        }
        assert_eq!(a.drawer_hit(row_rect(b, 5).center(), &e), None);
    }

    #[test]
    fn formatting_matches_cpu_ram_and_insufficient_history() {
        let mut e = cpu_fixture();
        assert_eq!(summary_headline(&e), "24% → 96%");
        assert!(summary_subline(&e).contains("vs 60s prior"));
        assert_eq!(format_delta(0, 0.001), "+<0.1pp");
        assert_eq!(format_delta(0, 0.), "0pp");
        assert_eq!(format_delta(0, 38.0), "+38pp");
        assert_eq!(format_delta(0, 19.5), "+19.5pp");
        assert_eq!(format_delta(1, 1024. * 1024.), "+1.0 MiB");
        assert_eq!(newcomer_text(&e).as_deref(), Some("New · Xcode (38%)"));
        assert_eq!(churn_text(&e), "+3 started  ·  1 exited");
        e.newcomer_at_marker = true;
        assert!(newcomer_text(&e).unwrap().contains("at marker"));
        e.incomplete = 1;
        assert!(churn_text(&e).contains("1 incomplete"));

        let mut ram = cpu_fixture();
        ram.kind = 1;
        ram.newcomer = Some((Arc::from("Xcode"), 1024. * 1024.));
        assert!(summary_subline(&ram).contains("vs previous reading"));
        assert_eq!(
            newcomer_text(&ram).as_deref(),
            Some("New · Xcode (1.0 MiB)")
        );

        e.baseline = None;
        assert_eq!(summary_headline(&e), "Insufficient history");
        assert_eq!(churn_text(&e), "Starts and exits unavailable");
        assert_eq!(newcomer_text(&e), None);
    }

    #[test]
    fn drawer_geometry_stays_inside_processes_panel_across_resizes() {
        let mut a = test_app();
        let e = cpu_fixture();
        for size in [a.viewport, Size::new(1950., 1100.), Size::new(1320., 790.)] {
            let _ = a.update(Msg::Resize(size));
            let b = a.processes();
            let close = close_rect(b);
            assert!(close.x >= b.x && close.x + close.width <= b.x + b.width);
            assert!(close.y >= b.y && close.y + close.height <= b.y + b.height);
            assert_eq!(a.drawer_hit(close.center(), &e), Some(5));

            let footer_y = b.y + b.height - FOOTER_H;
            for i in 0..MAX_ROWS {
                let rr = row_rect(b, i);
                assert!(rr.x >= b.x && rr.x + rr.width <= b.x + b.width);
                assert!(rr.y + rr.height <= footer_y);
            }
        }
    }
}
