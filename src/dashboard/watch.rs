//! A watch retains two small observations, never an entire live sample.
//! Missing counters are distinct from zero. Watch identities never migrate.
use super::{families, live::Process, History, Key, Sample};
use std::sync::Arc;

pub(super) const LIMIT: usize = 8;

#[derive(Clone)]
pub(super) struct Reading {
    pub task: Process,
    pub ms: u64,
    pub time: String,
    pub parent: Option<(Key, Arc<str>)>,
    pub cpu: f64,
}
impl Reading {
    fn new(s: &Sample, p: &Process) -> Self {
        Self {
            task: p.clone(),
            ms: s.ms,
            time: s
                .recorded_at
                .as_deref()
                .and_then(|v| chrono::DateTime::parse_from_rfc3339(v).ok())
                .map(|d| d.format("%H:%M:%S%.3f").to_string())
                .unwrap_or_else(|| s.time.clone()),
            parent: families::parent(s, p).map(|p| (p.key, p.name.clone())),
            cpu: p.cpu as f64 / s.threads.len().max(1) as f64,
        }
    }
    pub fn values(&self) -> [Option<f64>; 6] {
        let p = &self.task;
        [
            Some(self.cpu),
            Some(p.memory as f64),
            p.io.map(|v| v[0] as f64),
            p.io.map(|v| v[1] as f64),
            p.net.map(|v| v[0] as f64),
            p.net.map(|v| v[1] as f64),
        ]
    }
}

#[derive(Clone)]
pub(super) struct Track {
    pub first: Reading,
    pub last: Reading,
    pub partial: bool,
    missing: bool,
}

impl Track {
    pub fn key(&self) -> Key {
        self.last.task.key
    }
    pub(super) fn from(s: &Sample, p: &Process) -> Self {
        let last = Reading::new(s, p);
        Self {
            first: last.clone(),
            last,
            partial: false,
            missing: false,
        }
    }

    pub fn update(&mut self, s: &Sample) {
        if s.ms <= self.last.ms || self.key().1 == 0 {
            return;
        }
        if let Some(p) = s.find(self.key()) {
            self.partial |= self.missing || s.gap_before;
            self.missing = false;
            self.last = Reading::new(s, p);
        } else {
            self.missing = true;
        }
    }

    /// Locate the last retained observation at or before the requested time.
    /// A pinned baseline survives expiry. Never display a future observation.
    pub fn at(
        log: &History,
        key: Key,
        at: u64,
        pinned: Option<&Self>,
        anchor: Option<u64>,
    ) -> Option<Self> {
        if at < log.first() || log.data.is_empty() {
            return None;
        }
        if key.1 == 0 {
            let s = log.get(at);
            return Some(Self::from(s, s.find(key)?));
        }
        let pinned = pinned.filter(|t| t.first.ms <= at && t.key() == key);
        let previous = log
            .range(at, log.span)
            .rev()
            .find_map(|s| Some((s, s.find(key)?)));
        let upto = previous.map_or(at, |(s, _)| s.ms);
        let marked = anchor
            .filter(|ms| *ms <= upto && *ms >= log.first())
            .and_then(|ms| {
                let s = log.get(ms);
                Some(Self::from(s, s.find(key)?))
            });
        let mut track = if let Some(marked) = marked {
            marked
        } else if let Some(t) = pinned {
            if t.last.ms <= at {
                t.clone()
            } else {
                Self {
                    first: t.first.clone(),
                    last: t.first.clone(),
                    partial: false,
                    missing: false,
                }
            }
        } else {
            let (recent, p) = previous?;
            let start = log
                .range(recent.ms, 60_000)
                .find_map(|s| Some(Self::from(s, s.find(key)?)));
            start.unwrap_or_else(|| Self::from(recent, p))
        };
        if track.last.ms < log.first() {
            // Only a later observation can put this gap between the endpoints.
            track.missing = true;
        }
        if track.last.ms < at {
            for s in log.range(at, at - track.last.ms) {
                track.update(s)
            }
        }
        Some(track)
    }

    pub fn state(&self, s: &Sample) -> &'static str {
        if self.key().1 == 0 {
            "Unverified identity"
        } else if s.find(self.key()).is_some() {
            "Observed"
        } else if s.ms < self.first.ms {
            "Before watch"
        } else if s
            .tasks
            .iter()
            .any(|p| p.key.0 == self.key().0 && p.key.1 > self.key().1)
        {
            "PID reused"
        } else if s.archived {
            "Not retained"
        } else {
            "No longer listed"
        }
    }
}

#[derive(Default)]
pub(super) struct Watchlist(pub Vec<Track>);
impl Watchlist {
    pub fn get(&self, key: Key) -> Option<&Track> {
        self.0.iter().find(|t| t.key() == key)
    }
    pub fn update(&mut self, s: &Sample) {
        for item in &mut self.0 {
            item.update(s);
        }
    }
    pub fn toggle(&mut self, selected: &Track) {
        if let Some(i) = self.0.iter().position(|t| t.key() == selected.key()) {
            self.0.remove(i);
        } else if self.0.len() < LIMIT && selected.key().1 != 0 {
            self.0.push(selected.clone());
        }
    }
}
