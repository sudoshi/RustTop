//! One owner for all OS handles. A bounded stream prevents a slow UI from building a backlog.
use crate::metrics::{
    battery::BatteryMetrics, disk::DiskMetrics, gpu::GpuMetrics, memory::MemoryMetrics,
    network::NetworkMetrics, sensors::SensorMetrics,
};
use iced::futures::channel::mpsc;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

pub type Key = (u32, u64);
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Process {
    pub key: Key,
    /// A PID alone cannot identify a parent after it exits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Key>,
    /// Local alias only. Older recordings carry no membership data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<u16>,
    pub name: Arc<str>,
    pub cpu: f32,
    pub memory: u64,
    pub status: sysinfo::ProcessStatus,
    pub io: Option<[u64; 2]>,
    pub net: Option<[u64; 2]>,
}

/// One empty list returned by the recorder to the sampling thread. Neither
/// thread waits for the other. A missed exchange only costs an allocation.
#[derive(Clone, Default)]
pub(super) struct ProcessBuffer(Arc<Mutex<Vec<Process>>>);

impl ProcessBuffer {
    pub fn take(&self, count: usize) -> Vec<Process> {
        let mut rows = self
            .0
            .try_lock()
            .map(|mut slot| std::mem::take(&mut *slot))
            .unwrap_or_default();
        // Leave headroom for small changes in process count, but do not keep
        // a much larger allocation after a short-lived burst of processes.
        if rows.capacity() > count.saturating_mul(2).max(64) {
            rows = Vec::new();
        }
        if rows.capacity() < count {
            rows.reserve_exact(count.next_multiple_of(64));
        }
        rows
    }

    pub fn recycle(&self, rows: Vec<Process>) {
        debug_assert!(rows.is_empty());
        if let Ok(mut slot) = self.0.try_lock() {
            if slot.capacity() == 0 {
                *slot = rows;
            }
        }
    }
}

pub use crate::metrics::gpu::Gpu;
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Charge {
    pub percent: u8,
    pub charging: bool,
}
impl Charge {
    fn read(b: &BatteryMetrics) -> Option<Self> {
        b.batteries.iter().find_map(|p| {
            let pct = p.capacity_percent.filter(|v| (0. ..=100.).contains(v))?;
            Some(Self {
                percent: pct.round() as u8,
                charging: p.status.eq_ignore_ascii_case("charging"),
            })
        })
    }
}
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Sample {
    pub ms: u64,
    pub gap_before: bool,
    pub time: String,
    pub recorded_at: Option<String>,
    pub cpu: f32,
    pub threads: Vec<f32>,
    pub physical: Option<usize>,
    pub mhz: u64,
    pub gpu: Gpu,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_gpus: Vec<Gpu>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpu_clusters: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_temp: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub disk_temp: Option<f32>,
    pub ram: f32,
    pub total: u64,
    pub used: u64,
    pub available: u64,
    pub compressed: Option<u64>,
    pub wired: Option<u64>,
    pub swap: [u64; 2],
    pub pressure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery: Option<Charge>,
    pub network: [u64; 2],
    pub totals: [u64; 2],
    pub interfaces: Vec<(String, u64, u64)>,
    pub disks: Vec<crate::metrics::disk::DiskInfo>,
    pub io: [u64; 2],
    pub tasks: Vec<Process>,
    pub archived: bool,
}
impl Sample {
    pub fn gpus(&self) -> impl Iterator<Item = &Gpu> {
        std::iter::once(&self.gpu).chain(&self.other_gpus)
    }
    pub fn device(&self, id: &str) -> Option<&Gpu> {
        if self.gpu.id == id {
            Some(&self.gpu)
        } else {
            self.other_gpus.iter().find(|g| g.id == id)
        }
    }
    pub fn metric(&self, i: usize) -> Option<f32> {
        match i {
            0 => Some(self.cpu),
            1 => Some(self.ram),
            2 => self.gpu.busy,
            _ => Some(self.network[i - 3] as f32),
        }
    }
    pub fn find(&self, key: Key) -> Option<&Process> {
        self.tasks
            .binary_search_by_key(&key, |p| p.key)
            .ok()
            .map(|n| &self.tasks[n])
    }
    pub fn share(&self, id: Key, i: usize) -> Option<f32> {
        let p = self.find(id)?;
        match i {
            0 => Some(p.cpu / self.threads.len().max(1) as f32),
            1 => Some(p.memory as f32 * 100. / self.total.max(1) as f32),
            2 => None,
            _ => p.net.map(|n| n[i - 3] as f32),
        }
    }
}

#[derive(Default)]
struct Traffic {
    #[cfg(target_os = "macos")]
    last: Option<Instant>,
    #[cfg(target_os = "macos")]
    totals: HashMap<Key, [u64; 2]>,
    rates: HashMap<Key, [u64; 2]>,
}
impl Traffic {
    #[cfg(target_os = "macos")]
    fn update(&mut self, sys: &System) {
        // Request process-level byte counters only. No peers, URLs or command lines.
        let now = Instant::now();
        if self
            .last
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(1900))
        {
            return;
        }
        let elapsed = self.last.replace(now).map(|t| now.duration_since(t));
        let old = std::mem::take(&mut self.totals);
        self.rates.clear();
        let Ok(out) = std::process::Command::new("/usr/bin/nettop")
            .args(["-P", "-L", "1", "-n", "-J", "bytes_in,bytes_out"])
            .output()
        else {
            return;
        };
        if !out.status.success() {
            return;
        }
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some((pid, counts)) = parse_traffic(line) else {
                continue;
            };
            let Some(proc) = sys.process(sysinfo::Pid::from_u32(pid)) else {
                continue;
            };
            let key = (pid, proc.start_time());
            if key.1 == 0 {
                continue;
            }
            self.totals.insert(key, counts);
            if let (Some(before), Some(dt)) = (old.get(&key), elapsed) {
                self.rates.insert(
                    key,
                    std::array::from_fn(|i| {
                        crate::metrics::network::calculate_counter_rate(before[i], counts[i], dt)
                    }),
                );
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    fn update(&mut self, _: &System) {}
}
#[cfg(any(target_os = "macos", test))]
fn parse_traffic(line: &str) -> Option<(u32, [u64; 2])> {
    let mut fields = line.trim_end_matches(',').rsplitn(3, ',');
    let tx = fields.next()?.parse().ok()?;
    let rx = fields.next()?.parse().ok()?;
    let pid = fields.next()?.rsplit_once('.')?.1.parse().ok()?;
    Some((pid, [rx, tx]))
}

// An all-zero total is also what sysinfo reports when counters cannot be
// read. Only rank an idle interval after the OS has supplied a nonzero total.
fn disk_rates(d: sysinfo::DiskUsage, dt: Duration) -> Option<[u64; 2]> {
    if dt.is_zero()
        || d.total_read_bytes == 0 && d.total_written_bytes == 0
        || d.read_bytes > d.total_read_bytes
        || d.written_bytes > d.total_written_bytes
    {
        return None;
    }
    Some([d.read_bytes, d.written_bytes].map(|n| crate::metrics::network::calculate_rate(n, dt)))
}

fn cpu_clusters() -> Option<[u32; 2]> {
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        let out = std::process::Command::new("/usr/sbin/sysctl")
            .args([
                "-n",
                "hw.perflevel0.name",
                "hw.perflevel0.physicalcpu",
                "hw.perflevel1.name",
                "hw.perflevel1.physicalcpu",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        parse_clusters(&String::from_utf8(out.stdout).ok()?)
    }
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    None
}

#[cfg(any(test, all(target_os = "macos", target_arch = "aarch64")))]
fn parse_clusters(value: &str) -> Option<[u32; 2]> {
    let mut counts = [0; 2];
    let mut lines = value.lines();
    while let Some(name) = lines.next() {
        let i = match name.trim() {
            "Performance" => 0,
            "Efficiency" => 1,
            _ => return None,
        };
        counts[i] = lines.next()?.trim().parse().ok()?;
    }
    counts
        .iter()
        .all(|n| (1..=4096).contains(n))
        .then_some(counts)
}

pub struct Collector {
    buffer: ProcessBuffer,
    clusters: Option<[u32; 2]>,
    #[cfg(target_os = "linux")]
    containers: Option<super::containers::Tracker>,
    sys: System,
    physical: Option<usize>,
    memory: MemoryMetrics,
    battery: BatteryMetrics,
    net: NetworkMetrics,
    disk: DiskMetrics,
    gpu: GpuMetrics,
    sensors: SensorMetrics,
    traffic: Traffic,
    names: HashMap<Key, Arc<str>>,
    last: Instant,
    slow: Option<Instant>,
}
impl Collector {
    pub fn new(gpu: bool) -> Self {
        let mut c = Self {
            buffer: ProcessBuffer::default(),
            sys: System::new(),
            physical: System::physical_core_count(),
            clusters: cpu_clusters(),
            #[cfg(target_os = "linux")]
            containers: None,
            memory: MemoryMetrics::new(),
            battery: BatteryMetrics::new(),
            net: NetworkMetrics::new(),
            disk: DiskMetrics::new(),
            sensors: SensorMetrics::new(),
            gpu: if gpu {
                GpuMetrics::new()
            } else {
                GpuMetrics::disabled()
            },
            traffic: Traffic::default(),
            names: HashMap::new(),
            last: Instant::now(),
            slow: None,
        };
        c.sys.refresh_cpu_all();
        c.processes();
        c.net.update();
        c.last = Instant::now();
        c
    }
    #[cfg(target_os = "linux")]
    pub(super) fn set_containers(&mut self, registry: Option<super::containers::Registry>) {
        self.containers = registry.map(super::containers::Tracker::new);
    }

    fn processes(&mut self) {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .without_tasks(),
        );
    }
    pub fn collect(&mut self, origin: Instant) -> Sample {
        let now = Instant::now();
        let recorded = chrono::Local::now();
        let dt = now.duration_since(self.last);
        self.last = now;
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.processes();
        self.net.update();
        self.memory.update(&self.sys);
        self.gpu.update();
        if self
            .slow
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(5))
        {
            if self.slow.replace(now).is_some() {
                self.battery.update();
            }
            self.sys.refresh_cpu_frequency();
            self.disk.update_full();
            self.sensors.update();
        } else {
            self.disk.update_io();
        }
        self.traffic.update(&self.sys);
        let mut names = HashMap::with_capacity(self.sys.processes().len());
        let mut tasks = self.buffer.take(self.sys.processes().len());
        for (id, p) in self.sys.processes() {
            let key = (id.as_u32(), p.start_time());
            let text = p.name().to_string_lossy();
            let name = self
                .names
                .get(&key)
                .filter(|n| n.as_ref() == text)
                .cloned()
                .unwrap_or_else(|| Arc::from(text.as_ref()));
            let io = if key.1 != 0 && self.names.contains_key(&key) {
                disk_rates(p.disk_usage(), dt)
            } else {
                None
            };
            names.insert(key, name.clone());
            let parent = p.parent().and_then(|id| {
                let parent = self.sys.process(id)?;
                super::families::parent_key(key, (id.as_u32(), parent.start_time()))
            });
            tasks.push(Process {
                container: None,
                key,
                parent,
                name,
                cpu: p.cpu_usage().max(0.),
                memory: p.memory(),
                status: p.status(),
                io,
                net: self.traffic.rates.get(&key).copied(),
            });
        }
        #[cfg(target_os = "linux")]
        if let Some(tracker) = &mut self.containers {
            tracker.update(&mut tasks, now);
        }
        self.names = names;
        tasks.sort_unstable_by_key(|p| p.key);
        let m = &self.memory;
        let mut disks = self.disk.disks.clone();
        disks.retain(|d| d.total_space > 0);
        disks.sort_by_key(|d| (d.mount_point != "/", std::cmp::Reverse(d.total_space)));
        let io = [
            disks.iter().map(|d| d.read_rate).sum(),
            disks.iter().map(|d| d.write_rate).sum(),
        ];
        let temp = |keys: &[&str]| {
            self.sensors
                .components
                .iter()
                .filter(|s| keys.iter().any(|k| s.label.to_lowercase().contains(k)))
                .filter_map(|s| s.temperature)
                .filter(|t| (0.0..=130.).contains(t))
                .max_by(f32::total_cmp)
        };
        let mut gpu = self.gpu.devices.first().cloned().unwrap_or_default();
        // Only a single, identified Apple accelerator may use the SoC GPU sensors.
        if cfg!(target_os = "macos")
            && self.gpu.devices.len() == 1
            && self.clusters.is_some()
            && gpu.temp.is_none()
        {
            gpu.temp = temp(&["gpu mtr", "gpu die", "gpu temperature"]);
        }
        let mut interfaces: Vec<_> = self
            .net
            .interfaces
            .iter()
            .map(|n| (n.name.clone(), n.rx_rate, n.tx_rate))
            .collect();
        interfaces.sort_by_key(|v| std::cmp::Reverse(v.1 + v.2));
        interfaces.truncate(6);
        Sample {
            ms: now.duration_since(origin).as_millis() as u64,
            gap_before: false,
            time: recorded.format("%H:%M:%S").to_string(),
            recorded_at: Some(recorded.to_rfc3339_opts(chrono::SecondsFormat::Millis, false)),
            cpu: self.sys.global_cpu_usage().clamp(0., 100.),
            threads: self
                .sys
                .cpus()
                .iter()
                .map(|p| p.cpu_usage().clamp(0., 100.))
                .collect(),
            physical: self.physical,
            mhz: self.sys.cpus().first().map_or(0, |p| p.frequency()),
            gpu,
            other_gpus: self.gpu.devices.iter().skip(1).cloned().collect(),
            cpu_clusters: self.clusters,
            system_temp: temp(&["acpi zone", "computer", "soc die"]),
            cpu_temp: temp(&["cpu", "processor", "package id", "pacc mtr", "eacc mtr"]),
            disk_temp: temp(&["ssd", "nvme", "drive"]),
            ram: m.mem_usage_percent,
            total: m.total_mem,
            used: m.used_mem,
            available: m.available_mem,
            compressed: m.compressed_memory,
            wired: m.wired_memory,
            swap: [m.used_swap, m.total_swap],
            pressure: m.pressure_level.map(str::to_owned),
            battery: Charge::read(&self.battery),
            network: [self.net.total_rx_rate, self.net.total_tx_rate],
            totals: [
                self.net.interfaces.iter().map(|n| n.received_bytes).sum(),
                self.net
                    .interfaces
                    .iter()
                    .map(|n| n.transmitted_bytes)
                    .sum(),
            ],
            interfaces,
            disks,
            io,
            tasks,
            archived: false,
        }
    }
}
pub(super) fn stream(
    period: Duration,
    gpu: bool,
    origin: Instant,
    buffer: ProcessBuffer,
    #[cfg(target_os = "linux")] containers: Option<super::containers::Registry>,
) -> mpsc::Receiver<Arc<Sample>> {
    let (mut tx, rx) = mpsc::channel(1);
    std::thread::spawn(move || {
        let mut c = Collector::new(gpu);
        c.buffer = buffer;
        #[cfg(target_os = "linux")]
        c.set_containers(containers);
        let mut deadline = Instant::now() + period.min(Duration::from_millis(500));
        while !tx.is_closed() {
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
            if tx.is_closed() {
                break;
            }
            let sample = Arc::new(c.collect(origin));
            if let Err(e) = tx.try_send(sample) {
                if e.is_disconnected() {
                    break;
                }
            }
            deadline += period;
            if deadline < Instant::now() {
                deadline = Instant::now() + period;
            }
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clusters_use_provider_names_and_missing_topology_is_unknown() {
        assert_eq!(
            parse_clusters("Efficiency\n4\nPerformance\n8\n"),
            Some([8, 4])
        );
        assert!(parse_clusters("Performance\n8\n").is_none());
    }
    #[test]
    fn distinguishes_unreadable_disk_counters_from_a_measured_idle_interval() {
        let mut d = sysinfo::DiskUsage {
            total_read_bytes: 0,
            total_written_bytes: 0,
            read_bytes: 0,
            written_bytes: 0,
        };
        let dt = Duration::from_millis(500);
        assert_eq!(disk_rates(d, dt), None);
        d.total_read_bytes = 2048;
        assert_eq!(disk_rates(d, dt), Some([0, 0]));
        d.read_bytes = 100;
        assert_eq!(disk_rates(d, dt), Some([200, 0]));
    }

    #[test]
    fn process_network_counters() {
        assert_eq!(
            parse_traffic("com.example.app.17,200,300,"),
            Some((17, [200, 300]))
        );
        assert_eq!(parse_traffic("name,bytes_in,bytes_out,"), None);
    }
    #[test]
    #[ignore = "samples the local host"]
    fn live_smoke() {
        let mut c = Collector::new(true);
        let start = Instant::now();
        for i in 1..=8 {
            std::thread::sleep(
                (start + Duration::from_millis(i * 500)).saturating_duration_since(Instant::now()),
            );
            let s = c.collect(start);
            eprintln!("{}ms  threads {} cpu {:.1}% memory {}/{} GPU {:?} sensors {:?}/{:?} disks {} traffic {:?} processes {} per-pid rates {} took {}ms",s.ms,s.threads.len(),s.cpu,s.used,s.total,s.gpu.busy,s.cpu_temp,s.gpu.temp,s.disks.len(),s.network,s.tasks.len(),s.tasks.iter().filter(|p|p.net.is_some()).count(),start.elapsed().as_millis()-s.ms as u128);
            assert!(
                chrono::DateTime::parse_from_rfc3339(s.recorded_at.as_deref().unwrap()).is_ok()
            );
            assert!(s.total > 0 && !s.threads.is_empty() && !s.tasks.is_empty());
            assert!(s.tasks.iter().any(|p| p.key.0 == std::process::id()));
        }
    }
}
