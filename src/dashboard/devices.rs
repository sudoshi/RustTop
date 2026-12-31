//! Keep a continuous clock per accelerator, independent of display selection.
//! A mask refers to the device order of just its own sample, never the next one.
use super::{live::Gpu, *};
use std::collections::{BTreeMap, VecDeque};

#[derive(Default, Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Flags {
    pub high: u32,
    pub busy_marker: u32,
    pub heat_marker: u32,
}

impl Flags {
    pub fn valid(self, count: usize) -> bool {
        let mask = self.high | self.busy_marker | self.heat_marker;
        count <= 32 && (mask as u64) < (1u64 << count) && self.busy_marker & !self.high == 0
    }

    pub fn vacant(&self) -> bool {
        self.high == 0 && self.heat_marker == 0 && self.busy_marker == 0
    }

    pub fn marker(self, kind: usize) -> u32 {
        match kind {
            2 => self.busy_marker,
            3 => self.heat_marker,
            _ => 0,
        }
    }
}

#[derive(Default)]
pub(super) struct Episode {
    since: Option<u64>,
    pub active: bool,
}

impl Episode {
    pub fn rising(&mut self, ms: u64, high: bool) -> bool {
        if !high {
            *self = Self::default();
            return false;
        }
        let since = *self.since.get_or_insert(ms);
        let fire = !self.active && ms - since >= 2000;
        self.active |= fire;
        fire
    }
}

#[derive(Default)]
pub(super) struct Devices {
    pub selected: String,
    pub flags: VecDeque<Flags>,
    episodes: BTreeMap<String, [Episode; 2]>,
}

impl Devices {
    pub fn interrupt(&mut self) {
        self.episodes.clear();
    }

    pub fn observe(&mut self, sample: &Sample) -> Flags {
        if self.selected.is_empty() && !sample.gpu.id.is_empty() {
            self.selected.clone_from(&sample.gpu.id);
        }
        self.episodes.retain(|id, _| sample.device(id).is_some());
        let mut flags = Flags::default();
        for (n, g) in sample.gpus().enumerate().take(32) {
            if g.id.is_empty() && g.busy.is_none() && g.temp.is_none() && self.episodes.is_empty() {
                continue;
            }
            let [load, heat] = self.episodes.entry(g.id.clone()).or_default();
            if load.rising(sample.ms, g.busy.is_some_and(|v| v >= 90.)) {
                flags.busy_marker |= 1 << n;
            }
            if load.active {
                flags.high |= 1 << n;
            }
            if heat.rising(sample.ms, g.temp.is_some_and(|v| v >= 85.)) {
                flags.heat_marker |= 1 << n;
            }
        }
        self.flags.push_back(flags);
        flags
    }
}

impl Sample {
    pub(super) fn value_on(&self, index: usize, device: &str) -> Option<f32> {
        if index == 2 {
            self.device(device)?.busy
        } else {
            self.metric(index)
        }
    }
}

impl History {
    pub(super) fn gpu<'a>(&self, s: &'a Sample) -> &'a Gpu {
        static MISSING: std::sync::LazyLock<Gpu> = std::sync::LazyLock::new(Gpu::default);
        s.device(&self.devices.selected).unwrap_or(&MISSING)
    }

    pub(super) fn metric(&self, s: &Sample, index: usize) -> Option<f32> {
        s.value_on(index, &self.devices.selected)
    }

    pub(super) fn position(&self, s: &Sample) -> Option<usize> {
        s.gpus().position(|g| g.id == self.devices.selected)
    }

    pub(super) fn event_adapters(&self, ms: u64, kind: usize) -> u32 {
        if !matches!(kind, 2 | 3) {
            return 0;
        }
        let pos = self.data.partition_point(|s| s.ms < ms);
        self.devices.flags.get(pos).map_or(0, |v| v.marker(kind))
    }

    pub(super) fn switch_device(&mut self, at: u64, index: usize) {
        let Some(id) = self.get(at).gpus().nth(index).map(|g| g.id.clone()) else {
            return;
        };
        if id != self.devices.selected {
            self.devices.selected = id;
            // Rebuild just the bounded strip on an explicit device switch.
            self.overview = Default::default();
            self.overview
                .sync(&self.data, self.span, self.max_gap, &self.devices.selected);
        }
    }
}

impl App {
    pub(super) fn device_button(&self) -> Option<Rect> {
        if self.log.data.is_empty()
            || self.detail != Some(2)
            || self.edit
            || self.mini
            || self.tool.is_some()
        {
            return None;
        }
        let b = self.processes();
        let s = self.log.get(self.held());
        (!s.other_gpus.is_empty() || self.log.position(s).is_none() && !s.gpu.id.is_empty())
            .then(|| r(b.x + b.width - 174., b.y + 228., 154., 31.))
    }

    pub(super) fn next_device(&mut self) {
        if self.log.data.is_empty() {
            return;
        }
        let at = self.held();
        let s = self.log.get(at);
        if s.other_gpus.is_empty() && (s.gpu.id.is_empty() || self.log.position(s).is_some()) {
            return;
        }
        let next = self
            .log
            .position(s)
            .map_or(0, |i| (i + 1) % (s.other_gpus.len() + 1));
        self.log.switch_device(at, next);
        self.tween = None;
        self.ending.stage = end::Stage::Idle;
        self.suppress_hover = true;
    }
}
