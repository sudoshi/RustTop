//! A bounded snapshot of changes, taken before older process lists are compacted.
use super::{
    history::{History, MINUTE},
    live::{Key, Process, Sample},
};
use std::sync::Arc;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Change {
    pub key: Key,
    pub name: Arc<str>,
    pub before: f64,
    pub after: f64,
    pub delta: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Evidence {
    pub kind: usize,
    pub onset_ms: u64,
    pub fired_ms: u64,
    pub threshold: f32,
    pub baseline_ms: u64,
    pub baseline: Option<f32>,
    pub value: f32,
    pub rows: Vec<Change>,
    pub started: usize,
    pub exited: usize,
    pub incomplete: usize,
    pub newcomer: Option<(Arc<str>, f64)>,
    pub newcomer_at_marker: bool,
}

fn usage(sample: &Sample, task: &Process, kind: usize) -> f64 {
    if kind == 0 {
        f64::from(task.cpu) / sample.threads.len().max(1) as f64
    } else {
        task.memory as f64
    }
}

// Integrate left-held CPU readings, just like History::mean. Merge the sorted
// task lists with the final sample in linear time. Missing rows carry no weight.
fn average(samples: &[(&Sample, u64)], end: &Sample) -> (f32, Vec<Option<f64>>) {
    let mut sums = vec![(0., 0u64); end.tasks.len()];
    let mut system = 0.;
    let mut total = 0;
    for &(sample, ms) in samples {
        total += ms;
        system += f64::from(sample.cpu) * ms as f64;
        let mut tasks = sample.tasks.iter().peekable();
        for (task, (sum, weight)) in end.tasks.iter().zip(&mut sums) {
            while tasks.peek().is_some_and(|p| p.key < task.key) {
                tasks.next();
            }
            if let Some(p) = tasks.next_if(|p| p.key == task.key && p.cpu.is_finite()) {
                *sum += usage(sample, p, 0) * ms as f64;
                *weight += ms;
            }
        }
    }
    let values = sums
        .into_iter()
        .map(|(sum, ms)| {
            if ms == total && ms > 0 {
                Some(sum / ms as f64)
            } else {
                None
            }
        })
        .collect();
    ((system / total as f64) as f32, values)
}

impl Evidence {
    pub fn capture(
        log: &History,
        kind: usize,
        onset_ms: u64,
        threshold: f32,
        continuous_from: u64,
    ) -> Self {
        let end = log.data.back().expect("bookmark has a sample");
        let mut result = Self {
            kind,
            onset_ms,
            fired_ms: end.ms,
            threshold,
            baseline_ms: 0,
            baseline: None,
            value: if kind == 0 { end.cpu } else { end.ram },
            rows: vec![],
            started: 0,
            exited: 0,
            incomplete: 0,
            newcomer: None,
            newcomer_at_marker: false,
        };
        let floor = onset_ms.saturating_sub(MINUTE).max(continuous_from);
        let mut before = vec![];
        let mut during = vec![];
        let mut until = end.ms;
        for sample in log
            .range(end.ms, end.ms - floor + log.max_gap)
            .rev()
            .skip(1)
        {
            if until <= floor || sample.archived || !sample.metric(kind).is_some_and(f32::is_finite)
            {
                break;
            }
            let elapsed = until - sample.ms.max(floor);
            if sample.ms < onset_ms {
                result.baseline_ms += elapsed;
                before.push((sample, elapsed));
            } else {
                during.push((sample, elapsed));
            }
            until = sample.ms;
        }
        // Churn uses the same starting boundary as the comparison. The list
        // runs newest first. A task launched during the CPU baseline has no
        // complete pre-spike average and belongs with the newcomers.
        let boundary = if kind == 0 {
            before.last()
        } else {
            before.first()
        };
        let Some(&(initial, _)) = boundary else {
            return result;
        };
        let cpu = if kind == 0 {
            let (base, old) = average(&before, end);
            let (event, new) = average(&during, end);
            result.baseline = Some(base);
            result.value = event;
            Some((old, new))
        } else {
            result.baseline = Some(initial.ram);
            None
        };
        for (i, task) in end.tasks.iter().enumerate() {
            let Some(prior) = initial.find(task.key) else {
                result.started += 1;
                let event_average = cpu.as_ref().and_then(|(_, new)| new[i]);
                let v = event_average.unwrap_or_else(|| usage(end, task, kind));
                if v.is_finite() && result.newcomer.as_ref().is_none_or(|(_, best)| v > *best) {
                    result.newcomer = Some((task.name.clone(), v));
                    result.newcomer_at_marker = event_average.is_none();
                }
                continue;
            };
            let (before, after) = if let Some((old, new)) = &cpu {
                let (Some(a), Some(b)) = (old[i], new[i]) else {
                    result.incomplete += 1;
                    continue;
                };
                (a, b)
            } else {
                (prior.memory as f64, task.memory as f64)
            };
            let delta = after - before;
            if delta <= 0. {
                continue;
            }
            let rank = result.rows.partition_point(|row| row.delta >= delta);
            if rank < 5 {
                result.rows.insert(
                    rank,
                    Change {
                        key: task.key,
                        name: task.name.clone(),
                        before,
                        after,
                        delta,
                    },
                );
                result.rows.truncate(5);
            }
        }
        result.exited = initial.tasks.len() - (end.tasks.len() - result.started);
        result
    }
}
