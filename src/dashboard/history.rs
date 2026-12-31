use super::devices::{Devices, Episode};
use super::evidence::Evidence;
use super::live::{Key, Process, ProcessBuffer, Sample};
use crate::{
    alerts::{load_thresholds, LoadTracker},
    config::AlertConfig,
};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

pub const WINDOWS: [u64; 3] = [300_000, 900_000, 3_600_000];
pub const MINUTE: u64 = 60_000;
const KEEP: usize = 64;
pub const LABELS: [&str; 5] = [
    "High CPU",
    "High RAM",
    "High GPU",
    "High temperature",
    "Upload surge",
];
pub const PERIODS: [u64; 4] = [10_000, 60_000, 300_000, 900_000];

pub struct History {
    pub data: VecDeque<Arc<Sample>>,
    pub events: VecDeque<(u64, usize)>,
    pub span: u64,
    pub max_gap: u64,
    pub(super) overview: super::overview::Overview,
    pub(super) evidence: BTreeMap<(u64, usize), Evidence>,
    pub(super) alerts: AlertConfig,
    pub(super) active: [bool; 2],
    pub(super) cleared: Option<u64>,
    tracker: LoadTracker,
    continuous_from: Option<u64>,
    pub(super) glow: VecDeque<[bool; 3]>,
    pub(super) devices: Devices,
    cpu_heat: Episode,
    upload: Episode,
    compacted: usize,
    pub(super) buffer: ProcessBuffer,
    spare: Vec<Process>,
}
impl History {
    pub fn new(interval: u64) -> Self {
        Self {
            data: VecDeque::new(),
            events: VecDeque::new(),
            span: WINDOWS[1],
            max_gap: interval * 2 + 150,
            overview: Default::default(),
            alerts: AlertConfig::default(),
            tracker: LoadTracker::default(),
            active: [false; 2],
            cleared: None,
            continuous_from: None,
            glow: VecDeque::new(),
            evidence: BTreeMap::new(),
            devices: Default::default(),
            cpu_heat: Default::default(),
            upload: Default::default(),
            compacted: 0,
            buffer: Default::default(),
            spare: Vec::new(),
        }
    }
    pub fn last(&self) -> u64 {
        self.data.back().map_or(0, |s| s.ms)
    }
    pub fn first(&self) -> u64 {
        self.data.front().map_or(0, |s| s.ms)
    }
    pub fn get(&self, ms: u64) -> &Sample {
        let i = self.data.partition_point(|s| s.ms <= ms);
        &self.data[i.saturating_sub(1)]
    }
    pub fn step(&self, ms: u64, forward: bool) -> u64 {
        let i = if forward {
            self.data.partition_point(|s| s.ms <= ms)
        } else {
            self.data.partition_point(|s| s.ms < ms).saturating_sub(1)
        };
        self.data.get(i).map_or(self.last(), |s| s.ms)
    }
    pub fn trim(&mut self) {
        let min = self.last().saturating_sub(self.span);
        while self.first() < min {
            // Reuse one expired short list only if no in-flight save owns it.
            if let Some(mut old) = self
                .data
                .pop_front()
                .filter(|s| self.spare.capacity() == 0 && s.archived && s.tasks.capacity() == KEEP)
                .and_then(Arc::into_inner)
            {
                old.tasks.clear();
                self.spare = old.tasks;
            }
            self.glow.pop_front();
            self.devices.flags.pop_front();
            self.compacted = self.compacted.saturating_sub(1);
        }
        self.overview
            .sync(&self.data, self.span, self.max_gap, &self.devices.selected);
        while self.events.front().is_some_and(|e| e.0 < self.first()) {
            if let Some(key) = self.events.pop_front() {
                self.evidence.remove(&key);
            }
        }
    }
    pub fn interrupt(&mut self) {
        self.tracker = LoadTracker::default();
        self.active = [false; 2];
        self.cleared = None;
        self.continuous_from = None;
        self.devices.interrupt();
        self.cpu_heat = Default::default();
        self.upload = Default::default();
    }
    pub fn push(&mut self, mut s: Arc<Sample>, selected: Option<Key>) {
        if !self.data.is_empty() && s.ms <= self.last() {
            return;
        }
        if s.gap_before || s.ms - self.last() > self.max_gap {
            self.interrupt();
        }
        if self.continuous_from.is_none() && !self.data.is_empty() {
            Arc::make_mut(&mut s).gap_before = true;
        }
        let from = *self.continuous_from.get_or_insert(s.ms);
        let loads = self
            .tracker
            .observe(s.ms, self.max_gap, s.cpu, s.ram, &self.alerts);
        let thresholds = load_thresholds(&self.alerts);
        let mut glow = [false; 3];
        // Include the firing sample for RAM deltas and capture before trimming.
        self.data.push_back(Arc::clone(&s));
        for (i, state) in loads.iter().enumerate() {
            if self.active[i] && !state.active {
                self.cleared = Some(s.ms);
            }
            self.active[i] = state.active;
            if let Some(start) = state.onset {
                glow[i] = s.ms - start >= 2000;
                if state.bookmark {
                    let key = (s.ms, i);
                    self.events.push_back(key);
                    let evidence = Evidence::capture(self, i, start, thresholds[i], from);
                    self.evidence.insert(key, evidence);
                }
            }
        }
        let devices = self.devices.observe(&s);
        glow[2] = devices.high & 1 != 0;
        if devices.busy_marker != 0 {
            self.events.push_back((s.ms, 2));
        }
        if self
            .cpu_heat
            .rising(s.ms, s.cpu_temp.is_some_and(|v| v >= 90.))
            || devices.heat_marker != 0
        {
            self.events.push_back((s.ms, 3));
        }
        let surge = s.network[1] > 3 * 1024 * 1024
            && self
                .mean(s.ms, 4, MINUTE)
                .is_some_and(|m| s.network[1] as f32 > 2. * m);
        if self.upload.rising(s.ms, surge) {
            self.events.push_back((s.ms, 4));
        }
        self.glow.push_back(glow);
        self.trim();
        // Keep all rows for the current minute plus the 30-second process traces.
        // Bound longer recordings on machines with thousands of processes.
        let boundary = self.last().saturating_sub(90_000);
        while self.compacted < self.data.len() && self.data[self.compacted].ms < boundary {
            let sample = Arc::make_mut(&mut self.data[self.compacted]);
            compact(sample, selected, &self.buffer, &mut self.spare);
            self.compacted += 1;
        }
    }
    pub fn range(&self, at: u64, duration: u64) -> impl DoubleEndedIterator<Item = &Sample> {
        let start = self
            .data
            .partition_point(|s| s.ms < at.saturating_sub(duration));
        let end = self.data.partition_point(|s| s.ms <= at);
        self.data.range(start..end).map(Arc::as_ref)
    }
    pub fn mean(&self, at: u64, id: usize, span: u64) -> Option<f32> {
        let start = at.checked_sub(span)?;
        let mut prev = at;
        let mut gap = false;
        let mut sum = 0.;
        let mut total = 0;
        for s in self.range(at, span + self.max_gap).rev() {
            let elapsed = prev - s.ms.max(start);
            if let Some(v) = self
                .metric(s, id)
                .filter(|_| !gap && elapsed <= self.max_gap)
            {
                sum += v * elapsed as f32;
                total += elapsed;
            }
            if s.ms <= start {
                break;
            }
            gap = s.gap_before;
            prev = s.ms;
        }
        if total == 0 || total < span * 95 / 100 {
            return None;
        }
        Some(sum / total as f32)
    }
    pub fn high(&self, at: u64, i: usize) -> bool {
        let pos = self.data.partition_point(|s| s.ms <= at);
        if pos == 0 {
            return false;
        }
        if i == 2 {
            let s = &self.data[pos - 1];
            if let Some(n) = self.position(s) {
                return if n == 0 {
                    self.glow[pos - 1][2]
                } else {
                    self.devices.flags[pos - 1].high & (1 << n) != 0
                };
            }
            return false;
        }
        self.glow[pos - 1][i]
    }
    pub fn days_left(&self, at: u64) -> Option<u64> {
        let start = at.checked_sub(300_000)?;
        if self.first() > start {
            return None;
        }
        let disk = self.get(at).disks.first()?;
        let old = self.get(start).disks.first()?;
        if disk.mount_point != old.mount_point || disk.total_space != old.total_space {
            return None;
        }
        let loss = old.available_space.saturating_sub(disk.available_space);
        if loss < 16 * 1024 * 1024 {
            return None;
        }
        Some((disk.available_space as f64 / loss as f64 / 288.).ceil() as u64)
    }
}

/// Keep the selection and leaders from each measured resource. Empty ranks and
/// overlaps go back to CPU. Restore key order for binary search and evidence.
fn compact(
    sample: &mut Sample,
    selected: Option<Key>,
    buffer: &ProcessBuffer,
    spare: &mut Vec<Process>,
) {
    if sample.tasks.len() <= KEEP {
        return;
    }
    let tasks = &sample.tasks;
    let mut take = vec![false; tasks.len()];
    let mut remaining = KEEP;
    if let Some(i) = selected.and_then(|key| tasks.binary_search_by_key(&key, |p| p.key).ok()) {
        take[i] = true;
        remaining -= 1;
    }
    let mut indices: Vec<_> = (0..tasks.len()).filter(|&i| !take[i]).collect();
    let rate = |pair: Option<[u64; 2]>| pair.map_or(0, |v| v[0].saturating_add(v[1]));
    for metric in [1, 2, 3, 0] {
        let score = |i: usize| {
            let p = &tasks[i];
            match metric {
                1 => p.memory,
                2 => rate(p.io),
                3 => rate(p.net),
                _ => u64::from(p.cpu.max(0.).to_bits()),
            }
        };
        let n = if metric == 0 { remaining } else { KEEP / 4 };
        if n < indices.len() {
            indices.select_nth_unstable_by(n, |&i, &j| score(j).cmp(&score(i)).then(i.cmp(&j)));
        }
        for &i in indices.iter().take(n) {
            if metric == 0 || score(i) > 0 {
                take[i] = true;
                remaining -= 1;
            }
        }
        indices.retain(|&i| !take[i]);
    }
    let mut keep = take.into_iter();
    sample.tasks.retain(|_| keep.next().unwrap_or(false));
    // Shrinking a large allocation in place can leave a hole behind every
    // 64-row list. Keep the two allocation sizes separate across rollovers.
    spare.reserve_exact(KEEP);
    spare.append(&mut sample.tasks);
    let full = std::mem::replace(&mut sample.tasks, std::mem::take(spare));
    buffer.recycle(full);
    sample.archived = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn elapsed_time_not_sample_count() {
        for step in [250, 500, 1000] {
            let mut h = History::new(step);
            h.span = MINUTE;
            for n in 0..=120000 / step {
                h.push(
                    Arc::new(Sample {
                        ms: n * step,
                        cpu: 42.,
                        ..Sample::default()
                    }),
                    None,
                );
            }
            assert_eq!(h.last() - h.first(), MINUTE);
            assert_eq!(h.mean(h.last(), 0, MINUTE), Some(42.));
            assert_eq!(h.mean(h.last(), 2, MINUTE), None);
            assert_eq!(h.step(h.last(), false), h.last() - step);
        }
    }
    #[test]
    fn gaps_and_bookmarks() {
        let mut h = History::new(500);
        for ms in [500, 1000, 1500, 2000, 2500, 3000, 10000, 10500] {
            h.push(
                Arc::new(Sample {
                    ms,
                    cpu: 95.,
                    ..Sample::default()
                }),
                None,
            );
        }
        assert_eq!(h.events, [(2500, 0)]);
        assert_eq!(h.mean(10500, 0, 10_000), None);
    }
}
