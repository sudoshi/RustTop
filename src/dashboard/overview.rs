//! Preserve short peaks at recorder-strip resolution. The full sample list is
//! still used for navigation and evidence, never traversed to redraw the strip.
use super::live::Sample;
use std::{collections::VecDeque, sync::Arc};

type Point = (u64, f32);

#[derive(Clone, Copy)]
struct Extrema {
    low: Point,
    high: Point,
}

struct Bucket {
    first: u64,
    gap_before: bool,
    last: u64,
    metrics: [Option<Extrema>; 3],
}

impl Bucket {
    fn new(s: &Sample, device: &str) -> Self {
        Self {
            first: s.ms,
            gap_before: s.gap_before,
            last: s.ms,
            metrics: std::array::from_fn(|i| {
                let value = s.value_on(i, device).filter(|v| v.is_finite())?;
                Some(Extrema {
                    low: (s.ms, value),
                    high: (s.ms, value),
                })
            }),
        }
    }

    fn add(&mut self, s: &Sample, device: &str) {
        self.last = s.ms;
        for (i, metric) in self.metrics.iter_mut().enumerate() {
            // A missing measurement breaks the line for that metric only.
            let Some(value) = s.value_on(i, device).filter(|v| v.is_finite()) else {
                *metric = None;
                continue;
            };
            if let Some(range) = metric {
                if value < range.low.1 {
                    range.low = (s.ms, value);
                }
                if value >= range.high.1 {
                    range.high = (s.ms, value);
                }
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Overview {
    width: u64,
    buckets: VecDeque<Bucket>,
}

impl Overview {
    fn append(&mut self, sample: &Sample, max_gap: u64, device: &str) {
        if let Some(last) = self.buckets.back_mut() {
            if !sample.gap_before
                && sample.ms / self.width == last.first / self.width
                && sample.ms - last.last <= max_gap
            {
                last.add(sample, device);
                return;
            }
        }
        self.buckets.push_back(Bucket::new(sample, device));
    }

    pub fn sync(&mut self, data: &VecDeque<Arc<Sample>>, span: u64, max_gap: u64, device: &str) {
        let width = span.div_ceil(1200).max(1);
        if self.width != width {
            self.width = width;
            self.buckets.clear();
            for sample in data {
                self.append(sample, max_gap, device);
            }
            return;
        }
        let Some(first) = data.front() else {
            self.buckets.clear();
            return;
        };
        while self.buckets.front().is_some_and(|b| b.last < first.ms) {
            self.buckets.pop_front();
        }
        // Recompute only the partial leading bucket when its old extreme expires.
        if let Some(bucket) = self.buckets.front_mut().filter(|b| b.first < first.ms) {
            let end = bucket.last;
            *bucket = Bucket::new(first, device);
            for sample in data.iter().skip(1).take_while(|s| s.ms <= end) {
                bucket.add(sample, device);
            }
        }
        if let Some(last) = data
            .back()
            .filter(|s| self.buckets.back().is_none_or(|b| b.last < s.ms))
        {
            self.append(last, max_gap, device);
        }
    }

    pub fn trace(&self, metric: usize, max_gap: u64, mut plot: impl FnMut(u64, f32, bool)) {
        let mut previous = None;
        for b in &self.buckets {
            let Some(Extrema { low, high }) = b.metrics[metric] else {
                previous = None;
                continue;
            };
            let (a, z) = if low.0 < high.0 {
                (low, high)
            } else {
                (high, low)
            };
            plot(
                a.0,
                a.1,
                !b.gap_before && previous.is_some_and(|t: u64| b.first - t <= max_gap),
            );
            if a.0 != z.0 {
                plot(z.0, z.1, true);
            }
            previous = Some(b.last);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_trace_keeps_spikes_gaps_and_evictions() {
        let mut data = VecDeque::new();
        let mut overview = Overview::default();
        for n in 0..=14_400 {
            if (20..40).contains(&n) {
                continue;
            }
            data.push_back(Arc::new(Sample {
                ms: n * 250,
                cpu: if n == 1 { 99. } else { 2. },
                ..Default::default()
            }));
            overview.sync(&data, 3_600_000, 650, "");
        }
        let mut points = vec![];
        overview.trace(0, 650, |ms, v, join| points.push((ms, v, join)));
        assert!(points.len() <= 2402);
        assert!(points.contains(&(250, 99., true)));
        assert_eq!(points.iter().filter(|p| !p.2).count(), 2);
        overview.trace(2, 650, |_, _, _| panic!("unavailable GPU"));
        data.drain(..2);
        overview.sync(&data, 3_600_000, 650, "");
        overview.trace(0, 650, |ms, v, _| {
            assert!(ms >= 500);
            assert_eq!(v, 2.);
        });
    }
}
