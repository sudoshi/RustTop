//! Allowlisted aggregate telemetry. The agent never refreshes process lists.
use crate::metrics::{
    disk::{DiskInfo, DiskMetrics},
    gpu::{Gpu, GpuMetrics},
    memory::MemoryMetrics,
    network::NetworkMetrics,
    sensors::SensorMetrics,
};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use sysinfo::System;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pressure {
    Normal,
    Warning,
    Critical,
}
impl Pressure {
    pub fn from_label(s: &str) -> Option<Self> {
        match s {
            "normal" => Some(Self::Normal),
            "warning" => Some(Self::Warning),
            "critical" => Some(Self::Critical),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Storage {
    pub free: u64,
    pub total: u64,
}
impl Storage {
    pub fn used(self) -> f32 {
        (self.total.saturating_sub(self.free) as f64 * 100. / self.total.max(1) as f64) as f32
    }
    pub fn fullest(disks: &[DiskInfo]) -> Option<Self> {
        disks
            .iter()
            // The sealed macOS system volume shares its APFS container with
            // the writable Data volume. DiskMetrics already hides that twin.
            .filter(|d| {
                !d.read_only
                    || (cfg!(target_os = "macos")
                        && d.mount_point == "/"
                        && d.fs_type.eq_ignore_ascii_case("apfs"))
            })
            .filter(|d| d.total_space > 0 && d.available_space <= d.total_space)
            .map(|d| Self {
                free: d.available_space,
                total: d.total_space,
            })
            .max_by(|a, b| {
                a.used()
                    .total_cmp(&b.used())
                    .then_with(|| b.free.cmp(&a.free))
            })
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub ram: Option<f32>,
    pub pressure: Option<Pressure>,
    pub cpu: Option<f32>,
    pub gpu: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub storage: Option<Storage>,
    pub network: Option<[u64; 2]>,
}

/// The busiest measured GPU and its own temperature. Fall back to a
/// temperature-only adapter only if no adapter reported load.
pub fn accelerator<'a>(gpus: impl Iterator<Item = &'a Gpu>) -> (Option<f32>, Option<f32>) {
    let mut best = (None, None);
    for gpu in gpus {
        let busy = gpu.busy.filter(|n| (0. ..=100.).contains(n));
        let temp = gpu.temp.filter(|n| (0. ..=150.).contains(n));
        if busy > best.0 || (busy == best.0 && best.1.is_none()) {
            best = (busy, temp);
        }
    }
    best
}

impl Reading {
    pub fn valid(&self) -> bool {
        [self.ram, self.cpu, self.gpu]
            .into_iter()
            .flatten()
            .all(|v| (0. ..=100.).contains(&v))
            && [self.cpu_temp, self.gpu_temp]
                .into_iter()
                .flatten()
                .all(|v| (0. ..=150.).contains(&v))
            && self
                .storage
                .is_none_or(|s| s.total != 0 && s.free <= s.total)
            && (self.ram.is_some() || self.pressure.is_none())
    }

    /// Same column order for the table, sorting and trend lines.
    pub fn values(&self) -> [Option<f32>; 8] {
        [
            self.ram,
            self.cpu,
            self.gpu,
            self.cpu_temp,
            self.gpu_temp,
            self.storage.map(Storage::used),
            self.network.map(|v| v[0] as f32),
            self.network.map(|v| v[1] as f32),
        ]
    }
}

pub(super) struct Collector {
    sys: System,
    memory: MemoryMetrics,
    disk: DiskMetrics,
    net: NetworkMetrics,
    sensors: SensorMetrics,
    gpu: GpuMetrics,
    last_slow: Instant,
}

impl Collector {
    pub fn new(gpu: bool) -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        let mut net = NetworkMetrics::new();
        net.update();
        Self {
            sys,
            net,
            memory: MemoryMetrics::new(),
            disk: DiskMetrics::new(),
            sensors: SensorMetrics::new(),
            gpu: if gpu {
                GpuMetrics::new()
            } else {
                GpuMetrics::disabled()
            },
            last_slow: Instant::now(),
        }
    }
    pub fn read(&mut self) -> Reading {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.memory.update(&self.sys);
        self.net.update();
        self.gpu.update();
        if self.last_slow.elapsed() >= Duration::from_secs(5) {
            self.sensors.update();
            self.disk.update_full();
            self.last_slow = Instant::now();
        }
        let (gpu, mut gpu_temp) = accelerator(self.gpu.devices.iter());
        if cfg!(all(target_os = "macos", target_arch = "aarch64"))
            && self.gpu.devices.len() == 1
            && gpu_temp.is_none()
        {
            gpu_temp = self
                .sensors
                .hottest(&["gpu mtr", "gpu die", "gpu temperature"]);
        }
        let ram =
            (self.memory.total_mem > 0).then_some(self.memory.mem_usage_percent.clamp(0., 100.));
        Reading {
            ram,
            pressure: ram
                .and(self.memory.pressure_level)
                .and_then(Pressure::from_label),
            cpu: (!self.sys.cpus().is_empty()).then(|| self.sys.global_cpu_usage().clamp(0., 100.)),
            gpu,
            cpu_temp: self.sensors.cpu_temperature(),
            gpu_temp,
            storage: Storage::fullest(&self.disk.disks),
            network: (!self.net.interfaces.is_empty())
                .then_some([self.net.total_rx_rate, self.net.total_tx_rate]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_sealed_mac_boot_volume_represents_its_container_but_images_do_not() {
        let root = DiskInfo {
            read_only: true,
            mount_point: "/".into(),
            total_space: 300,
            available_space: 120,
            used_space: 180,
            usage_percent: 60.,
            fs_type: "APFS".into(),
            read_rate: 0,
            write_rate: 0,
        };
        let image = DiskInfo {
            mount_point: "/Volumes/Installer".into(),
            available_space: 0,
            ..root.clone()
        };
        assert_eq!(
            Storage::fullest(&[image, root]),
            cfg!(target_os = "macos").then_some(Storage {
                total: 300,
                free: 120
            })
        );
    }

    #[test]
    fn summary_is_aggregate_only_and_does_not_mix_adapters() {
        let gpus = [
            Gpu {
                busy: Some(13.),
                temp: Some(48.),
                ..Default::default()
            },
            Gpu {
                busy: Some(92.),
                temp: None,
                ..Default::default()
            },
        ];
        assert_eq!(accelerator(gpus.iter()), (Some(92.), None));
        assert_eq!(accelerator(gpus.iter().rev()), (Some(92.), None));
        assert_eq!(accelerator([Gpu::default()].iter()), (None, None));
        let disk = |free, total| DiskInfo {
            read_only: false,
            mount_point: "private-mount".into(),
            total_space: total,
            available_space: free,
            used_space: 0,
            usage_percent: 0.,
            fs_type: "private-type".into(),
            read_rate: 10,
            write_rate: 10,
        };
        let storage = Storage::fullest(&[
            disk(0, 0),
            disk(30, 100),
            disk(100, 1000),
            DiskInfo {
                read_only: true,
                ..disk(0, 100)
            },
        ]);
        let r = Reading {
            storage,
            network: Some([0, 12]),
            cpu: Some(0.),
            ..Default::default()
        };
        assert_eq!(
            r.values(),
            [
                None,
                Some(0.),
                None,
                None,
                None,
                Some(90.),
                Some(0.),
                Some(12.)
            ]
        );
        let v = serde_json::to_value(r).unwrap();
        assert_eq!(v.as_object().unwrap().len(), 8);
        assert_eq!(v["storage"], serde_json::json!({"free":100,"total":1000}));
        assert!(v["gpu"].is_null());
        assert!(!v.to_string().contains("private"));
        assert!(r.valid());
        assert!(!Reading {
            cpu: Some(101.),
            ..r
        }
        .valid());
        assert!(!Reading {
            gpu_temp: Some(f32::NAN),
            ..r
        }
        .valid());
        assert!(!Reading {
            storage: Some(Storage {
                free: 20,
                total: 10
            }),
            ..r
        }
        .valid());
    }
}
