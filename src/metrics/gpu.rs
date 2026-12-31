//! Keep discovery identities separate from the current reading. A failed query
//! clears that reading. Never carry forward utilization, fan or temperature.
#[cfg(any(target_os = "linux", test))]
mod drm;
#[cfg(any(target_os = "macos", test))]
mod mac;
#[cfg(any(windows, test))]
mod win;

#[cfg(not(target_os = "macos"))]
use nvml_wrapper::Nvml;

pub const MAX_DEVICES: usize = 32;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Gpu {
    // Recording v1 used an unnamed primary device and no additional devices.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    pub busy: Option<f32>,
    pub temp: Option<f32>,
    pub watts: Option<f32>,
    pub fan: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fan_percent: Option<u32>,
    pub clock: Option<u64>,
    pub vram: Option<(u64, u64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_bytes: Option<u64>,
}

impl Gpu {
    pub fn valid(&self) -> bool {
        self.name.len() <= 4096
            && self.id.len() <= 160
            && !self.id.chars().any(char::is_control)
            && self.busy.is_none_or(|v| (0. ..=100.).contains(&v))
            && self.temp.is_none_or(f32::is_finite)
            && self.watts.is_none_or(|v| v.is_finite() && v >= 0.)
            && self.vram.is_none_or(|(_, total)| total != 0)
    }
}

fn percent(v: f32) -> Option<f32> {
    (0. ..=100.).contains(&v).then_some(v)
}

#[cfg(not(target_os = "macos"))]
enum Source {
    #[cfg(target_os = "linux")]
    Drm(drm::SysfsGpuDiscovery),
    Nvidia {
        bus: Option<String>,
        uuid: Option<String>,
    },
    #[cfg(windows)]
    Windows { luid: u64, capacity: u64 },
}

pub struct GpuMetrics {
    pub devices: Vec<Gpu>,
    #[cfg(not(target_os = "macos"))]
    sources: Vec<Source>,
    #[cfg(not(target_os = "macos"))]
    nvml: Option<Nvml>,
    #[cfg(windows)]
    counters: Option<win::Counters>,
    #[cfg(target_os = "macos")]
    capacity: Option<u64>,
}

impl std::fmt::Debug for GpuMetrics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GpuMetrics")
            .field("devices", &self.devices)
            .finish()
    }
}

impl GpuMetrics {
    pub fn disabled() -> Self {
        Self {
            devices: vec![],
            #[cfg(not(target_os = "macos"))]
            sources: vec![],
            #[cfg(not(target_os = "macos"))]
            nvml: None,
            #[cfg(windows)]
            counters: None,
            #[cfg(target_os = "macos")]
            capacity: None,
        }
    }

    pub fn new() -> Self {
        let mut result = Self::disabled();
        #[cfg(target_os = "macos")]
        {
            (result.devices, result.capacity) = mac::discover();
        }
        #[cfg(not(target_os = "macos"))]
        {
            let mut found = vec![];
            #[cfg(target_os = "linux")]
            drm::discover(&mut found);
            result.nvml = Nvml::init().ok();
            if let Some(nvml) = &result.nvml {
                let mut adapters = vec![];
                for i in 0..nvml.device_count().unwrap_or(0) {
                    let Ok(dev) = nvml.device_by_index(i) else {
                        continue;
                    };
                    let name = dev.name().unwrap_or_else(|_| "NVIDIA GPU".into());
                    let bus = dev
                        .pci_info()
                        .ok()
                        .map(|pci| pci.bus_id)
                        .filter(|v| !v.is_empty());
                    let uuid = dev.uuid().ok();
                    if bus.is_some() || uuid.is_some() {
                        adapters.push((bus, uuid, name));
                    }
                }
                // Keep UUIDs private, using a deterministic slot only when PCI is absent.
                adapters.sort_unstable();
                for (slot, (bus, uuid, name)) in adapters.into_iter().enumerate() {
                    let id = bus
                        .as_ref()
                        .map(|b| format!("pci:{}", b.to_ascii_lowercase()))
                        .unwrap_or_else(|| format!("nvml:{slot}"));
                    found.push((
                        Gpu {
                            id,
                            name,
                            ..Default::default()
                        },
                        Source::Nvidia { bus, uuid },
                    ));
                }
            }
            #[cfg(windows)]
            {
                result.counters = win::discover(&mut found);
            }
            found.sort_by(|a, b| a.0.id.cmp(&b.0.id));
            found.dedup_by(|a, b| a.0.id == b.0.id);
            (result.devices, result.sources) = found.into_iter().take(MAX_DEVICES).unzip();
        }
        result
    }

    pub fn update(&mut self) {
        if self.devices.is_empty() {
            return;
        }
        #[cfg(target_os = "macos")]
        mac::refresh(&mut self.devices, self.capacity);
        #[cfg(not(target_os = "macos"))]
        {
            #[cfg(windows)]
            let values = self
                .counters
                .as_mut()
                .map(win::Counters::collect)
                .unwrap_or_default();
            for (gpu, source) in self.devices.iter_mut().zip(&self.sources) {
                *gpu = Gpu {
                    id: std::mem::take(&mut gpu.id),
                    name: std::mem::take(&mut gpu.name),
                    ..Default::default()
                };
                match source {
                    #[cfg(target_os = "linux")]
                    Source::Drm(drm) => drm.read(gpu),
                    Source::Nvidia { bus, uuid } => {
                        if let Some(nvml) = &self.nvml {
                            // A replacement on the same bus must not inherit a removed
                            // accelerator's readings.
                            let dev = match uuid {
                                Some(id) => nvml.device_by_uuid(id).ok(),
                                None => bus
                                    .as_ref()
                                    .and_then(|id| nvml.device_by_pci_bus_id(id).ok()),
                            };
                            if let Some(dev) = dev {
                                use nvml_wrapper::enum_wrappers::device::{
                                    Clock, TemperatureSensor,
                                };
                                gpu.busy = dev
                                    .utilization_rates()
                                    .ok()
                                    .and_then(|u| percent(u.gpu as f32));
                                gpu.temp = dev
                                    .temperature(TemperatureSensor::Gpu)
                                    .ok()
                                    .map(|v| v as f32);
                                gpu.clock = dev.clock_info(Clock::Graphics).ok().map(u64::from);
                                gpu.vram = dev
                                    .memory_info()
                                    .ok()
                                    .filter(|v| v.total > 0)
                                    .map(|v| (v.used, v.total));
                                gpu.watts = dev.power_usage().ok().map(|mw| mw as f32 / 1000.);
                                gpu.fan_percent = dev.fan_speed(0).ok();
                            }
                        }
                    }
                    #[cfg(windows)]
                    Source::Windows { luid, capacity } => {
                        if let Some(reading) = values.get(luid) {
                            reading.apply(gpu, *capacity);
                        }
                    }
                }
            }
        }
    }
}
