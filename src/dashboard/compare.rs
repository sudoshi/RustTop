//! A and B are real samples. Never infer a change from an absent process or
//! assign the previous occupant's readings to a recycled PID.
use super::*;

pub(super) const METRICS: [&str; 4] = ["CPU", "Memory", "Disk I/O", "Network"];

pub(super) fn value(s: &Sample, key: Key, metric: usize) -> Option<f64> {
    let task = s.find(key)?;
    let total = |v: [u64; 2]| v[0].saturating_add(v[1]) as f64;
    match metric {
        0 => Some(task.cpu as f64 / s.threads.len().max(1) as f64),
        1 => Some(task.memory as f64),
        2 => task.io.map(total),
        _ => task.net.map(total),
    }
    .filter(|v| v.is_finite())
}

pub(super) fn amount(n: f64, metric: usize, delta: bool) -> String {
    let sign = if delta && n > 0. {
        "+"
    } else if n < 0. {
        "−"
    } else {
        ""
    };
    let n = n.abs();
    let v = match metric {
        0 => {
            let unit = if delta { "pp" } else { "%" };
            if n > 0. && n < 0.05 {
                format!("<0.1{unit}")
            } else {
                format!("{n:.1}{unit}")
            }
        }
        1 => bytes(n.round() as u64),
        _ => rate(n.round() as u64),
    };
    format!("{sign}{v}")
}

pub(super) struct Pair {
    pub a: Arc<Sample>,
    pub b: Arc<Sample>,
    pub gap: bool,
    pub metric: usize,
    pub rows: Vec<(Key, f64, f64)>,
    matched: usize,
    missing: usize,
    only_b_leader: Option<(Key, f64)>,
}

impl Pair {
    fn new(history: &History, first: u64, second: u64) -> Option<Self> {
        let sample = |at| {
            let i = history.data.partition_point(|s| s.ms < at);
            history.data.get(i).filter(|s| s.ms == at).cloned()
        };
        let (a, b) = (sample(first)?, sample(second)?);
        let lo = first.min(second);
        let hi = first.max(second);
        let mut previous = lo;
        let gap = history.range(hi, hi - lo).skip(1).any(|s| {
            let flagged = s.gap_before || s.ms - previous > history.max_gap;
            previous = s.ms;
            flagged
        });
        let mut result = Self {
            a,
            b,
            gap,
            metric: 0,
            rows: vec![],
            matched: 0,
            missing: 0,
            only_b_leader: None,
        };
        result.rank(0);
        Some(result)
    }

    pub fn rank(&mut self, metric: usize) {
        self.metric = metric;
        self.rows.clear();
        self.matched = 0;
        self.missing = 0;
        self.only_b_leader = None;
        for task in &self.b.tasks {
            let key = task.key;
            if self.a.find(key).is_none() {
                if key.1 != 0 {
                    if let Some(v) = value(&self.b, key, metric) {
                        if self.only_b_leader.is_none_or(|(_, best)| v > best) {
                            self.only_b_leader = Some((key, v));
                        }
                    }
                }
                continue;
            }
            self.matched += 1;
            if key.1 == 0 {
                self.missing += 1;
                continue;
            }
            let (Some(a), Some(b)) = (value(&self.a, key, metric), value(&self.b, key, metric))
            else {
                self.missing += 1;
                continue;
            };
            if a == b {
                continue;
            }
            let i = self
                .rows
                .partition_point(|(_, x, y)| (y - x).abs() >= (b - a).abs());
            if i < 5 {
                self.rows.insert(i, (key, a, b));
                self.rows.truncate(5);
            }
        }
    }

    fn unmatched(&self) -> Option<String> {
        // An absent row can mean it was trimmed. Do not infer a launch or exit.
        let a = self.a.tasks.len() - self.matched;
        let b = self.b.tasks.len() - self.matched;
        if a + b == 0 {
            return None;
        }
        let mut text = format!("{a} only in A   ·   {b} only in B");
        if let Some((key, v)) = self.only_b_leader {
            let task = self.b.find(key)?;
            text.push_str(&format!(
                "   ·   B  {}  {}",
                charts::short(&task.name, 13),
                amount(v, self.metric, false)
            ));
        }
        Some(text)
    }

    fn caveat(&self) -> String {
        if self.a.ms == self.b.ms {
            return "Same reading. Mark A and choose a different time.".into();
        }
        let mut notes = vec![];
        if self.gap {
            notes.push("Sampling gap".into());
        }
        if self.a.archived || self.b.archived {
            notes.push("Trimmed lists".into());
        }
        if self.missing > 0 {
            notes.push(format!("{} unverified or missing", self.missing));
        }
        if notes.is_empty() {
            let partial = if self.unmatched().is_some() {
                "Partial  ·  "
            } else {
                ""
            };
            format!(
                "{partial}{} matching processes",
                self.matched - self.missing
            )
        } else {
            format!("Partial  ·  {}", notes.join("  ·  "))
        }
    }
}

fn metric_button(b: Rect, i: usize) -> Rect {
    let w = (b.width - 54.) / 4.;
    r(b.x + 18. + i as f32 * (w + 6.), b.y + 122., w, 30.)
}

impl App {
    pub(super) fn mark_time(&mut self) {
        if self.log.data.is_empty() {
            return;
        }
        self.anchor = Some(self.held());
        self.recorder = true;
        self.suppress_hover = true;
        self.ending.stage = end::Stage::Idle;
    }

    pub(super) fn compare_time(&mut self) {
        let at = self.held();
        let a = self
            .anchor
            .filter(|ms| *ms >= self.log.first())
            .unwrap_or_else(|| self.log.step(at, false));
        if let Some(pair) = Pair::new(&self.log, a, at) {
            self.show_tool(tools::Tool::Compare(Box::new(pair)));
        }
    }

    pub(super) fn pair_metric(&self, q: Point) -> Option<usize> {
        (0..4).find(|i| metric_button(self.processes(), *i).contains(q))
    }

    pub(super) fn draw_pair(&self, f: &mut Frame, pair: &Pair) {
        let b = self.processes();
        let x = b.x + 18.;
        let y = b.y;
        let right = b.x + b.width - 18.;
        title(f, x, y + 29., "Compare readings");
        button(f, drawer::close_rect(b), "Close", false);
        for (i, (name, s)) in [("A", &pair.a), ("B", &pair.b)].into_iter().enumerate() {
            let xx = x + i as f32 * (b.width - 24.) / 2.;
            label(
                f,
                xx,
                y + 65.,
                format!("{name}    {}   ·   {} ms", s.time, s.ms),
                13.,
                if i == 0 { PU } else { CY },
            );
            label(
                f,
                xx,
                y + 91.,
                format!("CPU  {:.1}%     RAM  {:.1}%", s.cpu, s.ram),
                14.,
                WH,
            );
        }
        for (i, name) in METRICS.iter().enumerate() {
            button(f, metric_button(b, i), name, pair.metric == i);
        }
        let warning = pair.caveat();
        let offset = if let Some(unmatched) = pair.unmatched() {
            label(f, x, y + 186., unmatched, 11.5, WH);
            167.
        } else {
            177.
        };
        label(
            f,
            x,
            y + offset,
            charts::short(&warning, 67),
            12.5,
            if warning.starts_with("Partial") {
                OR
            } else {
                MUT
            },
        );
        let cols = [right - 218., right - 112., right];
        label(f, x, y + 208., "Largest changes", 12., MUT);
        for (j, t) in ["A", "B", "B − A"].into_iter().enumerate() {
            end(f, cols[j], y + 208., t, 12., MUT);
        }
        if pair.rows.is_empty() {
            let reason = if pair.matched == pair.missing {
                "No comparable measurements"
            } else {
                "No change in matching processes"
            };
            center(f, b.center_x(), y + 298., reason, 14., MUT);
        }
        for (i, &(key, a, z)) in pair.rows.iter().enumerate() {
            let cy = y + 238. + i as f32 * 41.;
            let task = pair.b.find(key).unwrap();
            label(f, x, cy - 6., charts::short(&task.name, 21), 13., WH);
            label(f, x, cy + 10., format!("PID {}", key.0), 11., MUT);
            end(f, cols[0], cy, amount(a, pair.metric, false), 12., MUT);
            end(f, cols[1], cy, amount(z, pair.metric, false), 12., WH);
            end(
                f,
                cols[2],
                cy,
                amount(z - a, pair.metric, true),
                12.,
                if z > a { OR } else { GN },
            );
        }
        let note = match pair.metric {
            0 => "CPU uses percentage points of machine capacity.",
            1 => "Shared pages can count toward several processes.",
            2 => "Read and write rates combined, where measured.",
            _ => "Receive and send rates combined, where measured.",
        };
        label(f, x, b.y + b.height - 48., note, 12., MUT);
        label(
            f,
            x,
            b.y + b.height - 22.,
            "1 – 4   Change metric     ·     Esc   Close",
            12.,
            PU,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::live::Process;

    #[test]
    fn lists_exclusive_rows_and_ranks_only_measured_verified_newcomers() {
        let mut h = History::new(500);
        assert!(Pair::new(&h, 0, 500).is_none());
        let task = |key, name: &str, cpu| Process {
            container: None,
            parent: None,
            key,
            name: name.into(),
            cpu,
            memory: 123,
            io: None,
            net: None,
            status: sysinfo::ProcessStatus::Run,
        };
        let sample = |ms, tasks| {
            Arc::new(Sample {
                ms,
                threads: vec![20.; 2],
                tasks,
                ..Default::default()
            })
        };
        h.push(
            sample(0, vec![task((1, 1), "A", 5.), task((3, 1), "Same", 20.)]),
            None,
        );
        h.push(
            sample(
                500,
                vec![
                    task((1, 2), "Compiler", 120.),
                    task((2, 0), "Unverified", 150.),
                    task((3, 1), "Same", 20.),
                ],
            ),
            None,
        );
        assert!(Pair::new(&h, 0, 600).is_none());
        let mut pair = Pair::new(&h, 0, 500).unwrap();
        assert!(pair.rows.is_empty() && pair.caveat().starts_with("Partial"));
        let note = pair.unmatched().unwrap();
        assert!(note.contains("1 only in A") && note.contains("2 only in B"));
        assert!(note.contains("Compiler  60.0%") && !note.contains("Unverified"));
        pair.rank(2);
        assert!(pair.only_b_leader.is_none());
        assert_eq!(pair.missing, 1);
    }

    #[test]
    fn respects_identity_missing_rates_and_direction() {
        let mut h = History::new(500);
        for ms in [500, 3000] {
            let tasks = (1..=3)
                .map(|id| Process {
                    container: None,
                    parent: None,
                    key: (id, if id == 2 { ms } else { 1 }),
                    name: "P".into(),
                    cpu: if ms == 500 { 10. } else { 50. },
                    memory: ms,
                    status: sysinfo::ProcessStatus::Run,
                    io: if id == 3 { None } else { Some([ms, 0]) },
                    net: None,
                })
                .collect();
            h.push(
                Arc::new(Sample {
                    ms,
                    threads: vec![20.; 4],
                    tasks,
                    archived: ms == 500,
                    ..Default::default()
                }),
                None,
            );
        }
        let mut pair = Pair::new(&h, 3000, 500).unwrap();
        assert_eq!(pair.rows.len(), 2);
        assert_eq!(pair.rows[0], ((1, 1), 12.5, 2.5));
        assert!(pair.caveat().contains("Sampling gap") && pair.caveat().contains("Trimmed"));
        pair.rank(2);
        assert_eq!(pair.rows.len(), 1);
        assert_eq!(pair.missing, 1);
        pair.rank(3);
        assert!(pair.rows.is_empty());
    }
}
