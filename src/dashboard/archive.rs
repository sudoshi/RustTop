//! A recording contains display samples and the original bookmark decisions.
//! Decoding never calls the live rule evaluator or launches a collector.
use super::{evidence::Evidence, history, report, History, Sample};
use flate2::{bufread::MultiGzDecoder, write::GzEncoder, Compression};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) const EXT: &str = "rusttop";
const FORMAT: &str = "rusttop.recording";
const VERSION: u32 = 1;
const MAX_SAMPLES: usize = 16_000;
const MAX_TASKS: usize = 2_500_000;
const MAX_ROW: usize = 8 << 20;
const MAX_PAYLOAD: usize = 512 << 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Header {
    format: String,
    schema_version: u32,
    version: String,
    span_ms: u64,
    max_gap_ms: u64,
    samples: usize,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    gpu_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SavedSample {
    sample: Arc<Sample>,
    glow: [bool; 3],
    markers: [bool; 5],
    #[serde(default, skip_serializing_if = "super::devices::Flags::vacant")]
    devices: super::devices::Flags,
    evidence: [Option<Evidence>; 2],
}

#[derive(Clone, Debug)]
pub(super) struct Recording {
    header: Header,
    frames: Vec<SavedSample>,
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

impl Header {
    fn check(&self) -> io::Result<()> {
        if self.format != FORMAT || self.schema_version != VERSION {
            return Err(invalid("Unsupported recording format or version"));
        }
        if self.gpu_id.len() > 160
            || self.gpu_id.chars().any(char::is_control)
            || !(1..=MAX_SAMPLES).contains(&self.samples)
            || !history::WINDOWS.contains(&self.span_ms)
            || !(650..=120_150).contains(&self.max_gap_ms)
        {
            return Err(invalid("Invalid recording length or sampling interval"));
        }
        Ok(())
    }
}

impl SavedSample {
    fn check(&self) -> io::Result<()> {
        let s = &self.sample;
        let pct = |v: f32| (0.0..=100.0).contains(&v);
        if s.ms > u64::MAX / 2
            || !pct(s.cpu)
            || !pct(s.ram)
            || s.threads.len() > 4096
            || s.threads.is_empty()
            || s.threads.iter().any(|v| !pct(*v))
            || s.battery.is_some_and(|v| v.percent > 100)
            || s.cpu_clusters
                .is_some_and(|v| v.iter().any(|n| !(1..=4096).contains(n)))
            || s.other_gpus.len() >= crate::metrics::gpu::MAX_DEVICES
            || !self.devices.valid(1 + s.other_gpus.len())
            || self.devices.busy_marker != 0 && !self.markers[2]
            || self.devices.heat_marker != 0 && !self.markers[3]
            || s.gpus().any(|g| !g.valid())
            || (!s.other_gpus.is_empty() && {
                let mut ids = std::collections::HashSet::new();
                s.gpus().any(|g| g.id.is_empty() || !ids.insert(&g.id))
            })
            || s.cpu_temp
                .into_iter()
                .chain(s.disk_temp)
                .chain(s.system_temp)
                .any(|v| !v.is_finite())
            || s.pressure.as_ref().is_some_and(|v| v.len() > 128)
            || s.interfaces.iter().any(|(name, _, _)| name.len() > 4096)
            || s.disks.iter().any(|d| {
                d.mount_point.len() > 4096 || d.fs_type.len() > 4096 || !pct(d.usage_percent)
            })
            || s.time.len() > 32
            || s.time.chars().any(char::is_control)
            || s.recorded_at
                .as_ref()
                .is_some_and(|v| chrono::DateTime::parse_from_rfc3339(v).is_err())
            || s.interfaces.len() > 64
            || s.disks.len() > 4096
            || s.tasks.len() > 32_768
            || s.tasks.windows(2).any(|p| p[0].key >= p[1].key)
            || s.tasks.iter().any(|p| {
                p.name.len() > 4096
                    || !(0.0..=1_000_000.).contains(&p.cpu)
                    || p.container
                        .is_some_and(|n| n == 0 || p.key.0 == 0 || p.key.1 == 0)
            })
        {
            return Err(invalid("Invalid sample, process order or measurement"));
        }
        for (i, item) in self.evidence.iter().enumerate() {
            if self.markers[i] != item.is_some() {
                return Err(invalid("Bookmark evidence is missing or orphaned"));
            }
            if let Some(e) = item {
                if e.kind != i
                    || e.fired_ms != s.ms
                    || e.onset_ms > s.ms
                    || s.ms - e.onset_ms < 2000
                    || e.baseline_ms > history::MINUTE
                    || !e.threshold.is_finite()
                    || !pct(e.value)
                    || e.baseline.is_some_and(|v| !pct(v))
                    || e.newcomer
                        .as_ref()
                        .is_some_and(|(n, v)| n.len() > 4096 || !v.is_finite() || *v < 0.)
                    || e.rows.len() > 5
                    || e.rows.iter().any(|p| {
                        !p.delta.is_finite()
                            || p.delta <= 0.
                            || p.name.len() > 4096
                            || p.before < 0.
                            || p.after - p.before != p.delta
                    })
                    || e.rows.windows(2).any(|p| p[0].delta < p[1].delta)
                    || e.baseline.is_none() && (!e.rows.is_empty() || e.newcomer.is_some())
                {
                    return Err(invalid("Invalid bookmark timing or ranking"));
                }
            }
        }
        Ok(())
    }
}

impl Recording {
    pub fn capture(h: &History) -> Self {
        let mut events = h.events.iter().copied().peekable();
        let frames = h
            .data
            .iter()
            .zip(&h.glow)
            .enumerate()
            .map(|(index, (sample, glow))| {
                let mut markers = [false; 5];
                while let Some((_, kind)) = events.next_if(|(ms, _)| *ms == sample.ms) {
                    markers[kind] = true;
                }
                SavedSample {
                    sample: sample.clone(),
                    glow: *glow,
                    devices: h.devices.flags[index],
                    markers,
                    evidence: std::array::from_fn(|kind| {
                        h.evidence.get(&(sample.ms, kind)).cloned()
                    }),
                }
            })
            .collect();
        Self {
            header: Header {
                format: FORMAT.into(),
                schema_version: VERSION,
                version: env!("CARGO_PKG_VERSION").into(),
                span_ms: h.span,
                max_gap_ms: h.max_gap,
                samples: h.data.len(),
                gpu_id: h.devices.selected.clone(),
            },
            frames,
        }
    }

    pub fn save(&self, dir: &Path) -> io::Result<PathBuf> {
        self.header.check()?;
        report::write_new(dir, "recording", EXT, |file| self.encode(file))
    }

    fn encode(&self, out: impl Write) -> io::Result<()> {
        let mut compressed = GzEncoder::new(out, Compression::fast());
        let mut line = Vec::new();
        let mut bytes_left = MAX_PAYLOAD;
        let mut tasks_left = MAX_TASKS;
        for i in 0..=self.frames.len() {
            line.clear();
            if i == 0 {
                serde_json::to_writer(&mut line, &self.header)?;
            } else {
                let frame = &self.frames[i - 1];
                frame.check()?;
                tasks_left = tasks_left
                    .checked_sub(frame.sample.tasks.len())
                    .ok_or_else(|| {
                        invalid("Too many process rows. Choose a shorter recording window.")
                    })?;
                serde_json::to_writer(&mut line, frame)?;
            }
            line.push(b'\n');
            if line.len() > MAX_ROW || line.len() > bytes_left {
                return Err(invalid("Recording too large. Choose a shorter window."));
            }
            bytes_left -= line.len();
            compressed.write_all(&line)?;
        }
        compressed.finish()?;
        Ok(())
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        if !meta.is_file() || meta.len() > MAX_PAYLOAD as u64 {
            return Err(invalid("Select a regular recording file under 512 MiB"));
        }
        Self::decode(File::open(path)?)
    }

    fn decode(input: impl Read) -> io::Result<Self> {
        let mut compressed = BufReader::new(MultiGzDecoder::new(BufReader::new(input)));
        let mut line = Vec::new();
        let mut bytes_left = MAX_PAYLOAD;
        let mut read_line = |line: &mut Vec<u8>| -> io::Result<()> {
            line.clear();
            let count = compressed
                .by_ref()
                .take(MAX_ROW.min(bytes_left) as u64)
                .read_until(b'\n', line)?;
            if !line.ends_with(b"\n") {
                return Err(invalid("Truncated or oversized recording"));
            }
            bytes_left -= count;
            Ok(())
        };
        read_line(&mut line)?;
        let header: Header = serde_json::from_slice(&line)?;
        header.check()?;
        let mut frames: Vec<SavedSample> = Vec::with_capacity(header.samples);
        let mut tasks_left = MAX_TASKS;
        for _ in 0..header.samples {
            read_line(&mut line)?;
            let frame: SavedSample = serde_json::from_slice(&line)?;
            frame.check()?;
            let sample = &frame.sample;
            tasks_left = tasks_left
                .checked_sub(sample.tasks.len())
                .ok_or_else(|| invalid("Too many process rows"))?;
            if frames
                .last()
                .is_some_and(|last| sample.ms <= last.sample.ms)
                || frames
                    .first()
                    .is_some_and(|first| sample.ms - first.sample.ms > header.span_ms)
            {
                return Err(invalid("Unordered samples or invalid time range"));
            }
            frames.push(frame);
        }
        // Reading through EOF also verifies the gzip trailer and catches bad CRCs.
        if !compressed.fill_buf()?.is_empty() {
            return Err(invalid("Unexpected data after the final sample"));
        }
        Ok(Self { header, frames })
    }

    pub fn into_history(self) -> History {
        let mut h = History::new((self.header.max_gap_ms - 150) / 2);
        h.max_gap = self.header.max_gap_ms;
        h.span = self.header.span_ms;
        h.devices.selected = self.header.gpu_id;
        if h.devices.selected.is_empty() {
            if let Some(first) = self.frames.first() {
                h.devices.selected.clone_from(&first.sample.gpu.id);
            }
        }
        for frame in self.frames {
            let ms = frame.sample.ms;
            h.data.push_back(frame.sample);
            h.glow.push_back(frame.glow);
            h.devices.flags.push_back(frame.devices);
            for (i, active) in frame.markers.into_iter().enumerate() {
                if active {
                    h.events.push_back((ms, i));
                }
            }
            for (i, item) in frame.evidence.into_iter().enumerate() {
                if let Some(e) = item {
                    h.evidence.insert((ms, i), e);
                }
            }
        }
        h.trim();
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> History {
        let mut h = History::new(500);
        for ms in [0, 500, 1000, 1500, 2000, 2500, 3000, 3500, 4000, 4500, 8500] {
            let percent = if !(500..3500).contains(&ms) { 15. } else { 95. };
            if ms == 4000 {
                h.interrupt();
            }
            h.push(
                Arc::new(Sample {
                    ms,
                    threads: vec![percent; 2],
                    cpu: percent,
                    ram: percent,
                    time: "12:30:10".into(),
                    tasks: vec![super::super::live::Process {
                        container: None,
                        parent: None,
                        key: (100, 500),
                        name: "Example".into(),
                        memory: ms,
                        cpu: percent,
                        io: None,
                        net: None,
                        status: sysinfo::ProcessStatus::Run,
                    }],
                    ..Default::default()
                }),
                None,
            );
        }
        h
    }

    #[test]
    fn opens_original_schema_one_fixture() {
        // Keep the fixture independent of the current Serialize implementations.
        let mut gzip = GzEncoder::new(Vec::new(), Compression::fast());
        gzip.write_all(include_bytes!("fixtures/recording-v1.jsonl"))
            .unwrap();
        let bytes = gzip.finish().unwrap();
        let h = Recording::decode(&bytes[..]).unwrap().into_history();
        assert_eq!(h.data.len(), 4);
        let first = h.get(h.first());
        assert!(first.archived);
        assert_eq!(first.gpu.vram, Some((1024, 8192)));
        assert_eq!(first.disks[0].mount_point, "/example");
        assert_eq!(first.interfaces[0].0, "example0");
        assert_eq!(first.pressure.as_deref(), Some("normal"));
        assert_eq!(first.tasks[0].io, Some([100, 200]));
        assert_eq!(first.tasks[0].net, Some([25, 50]));
        assert_eq!(h.events.len(), 2);
        assert_eq!(h.evidence[&(62000, 0)].rows[0].name.as_ref(), "Compiler");
        assert_eq!(h.evidence[&(62000, 1)].rows.len(), 5);
    }

    #[test]
    fn archive_preserves_evidence_and_pause_gaps_without_replaying_alerts() {
        let dir = tempfile::tempdir().unwrap();
        let h = log();
        let path = Recording::capture(&h).save(dir.path()).unwrap();
        let r = Recording::load(&path).unwrap().into_history();
        assert_eq!(r.events, h.events);
        assert_eq!(r.active, [false; 2]);
        assert_eq!(r.data.len(), h.data.len());
        assert_eq!(r.evidence[&(2500, 0)].rows[0].delta, 40.);
        assert_eq!(r.evidence[&(2500, 1)].rows[0].delta, 2500.);
        assert!(r.high(2500, 0));
        assert!(r.get(4000).gap_before && r.get(8500).gap_before);
        assert!(!r.get(4500).gap_before);
        assert_eq!(
            r.get(4500).find((100, 500)).unwrap().name.as_ref(),
            "Example"
        );
    }

    #[test]
    fn malformed_unsupported_and_out_of_order_archives_fail_cleanly() {
        let original = Recording::capture(&log());
        let mut bytes = vec![];
        original.encode(&mut bytes).unwrap();
        assert!(Recording::decode(&bytes[..bytes.len() - 3]).is_err());
        let n = bytes.len();
        bytes[n - 7] ^= 1;
        assert!(Recording::decode(&bytes[..]).is_err());
        assert!(Recording::decode(&b"garbage"[..]).is_err());
        for invalid in 0..4 {
            let mut recording = original.clone();
            match invalid {
                0 => recording.header.schema_version = 99,
                1 => recording.frames.swap(0, 2),
                2 => recording.header.samples -= 1,
                _ => recording.header.samples = MAX_SAMPLES + 1,
            }
            let mut bytes = vec![];
            recording.encode(&mut bytes).unwrap();
            assert!(Recording::decode(&bytes[..]).is_err());
        }
    }
}
