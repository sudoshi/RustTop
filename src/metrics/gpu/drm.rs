//! DRM enumeration can reorder cards. Use PCI addresses when the driver
//! exposes them and verify the address at each refresh.
use super::Gpu;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn sysfs_id(card: &Path) -> String {
    read_sysfs_string(&card.join("device/uevent"))
        .and_then(|v| {
            v.lines()
                .find_map(|line| line.strip_prefix("PCI_SLOT_NAME="))
                .filter(|s| !s.is_empty())
                .map(|s| format!("pci:{}", s.to_ascii_lowercase()))
        })
        .unwrap_or_else(|| {
            format!(
                "drm:{}",
                card.file_name().unwrap_or_default().to_string_lossy()
            )
        })
}

#[cfg(target_os = "linux")]
pub(super) fn discover(found: &mut Vec<(Gpu, super::Source)>) {
    let root = Path::new("/sys/class/drm");
    for card in discover_amd_gpus_in(root)
        .into_iter()
        .chain(discover_intel_gpus_in(root))
    {
        found.push((
            Gpu {
                id: card.id.clone(),
                name: card.name.clone(),
                ..Default::default()
            },
            super::Source::Drm(card),
        ));
    }
}

impl SysfsGpuDiscovery {
    pub fn read(&self, gpu: &mut Gpu) {
        if sysfs_id(&self.card_path) != self.id {
            return;
        }
        let dev = self.card_path.join("device");
        gpu.busy = read_sysfs_f32(&dev.join("gpu_busy_percent")).and_then(super::percent);
        gpu.vram = read_sysfs_u64(&dev.join("mem_info_vram_used"))
            .zip(read_sysfs_u64(&dev.join("mem_info_vram_total")).filter(|t| *t > 0));
        if let Some(hw) = &self.hwmon_path {
            gpu.temp = read_sysfs_f32(&hw.join("temp1_input"))
                .or_else(|| read_sysfs_f32(&hw.join("temp2_input")))
                .map(|v| v / 1000.);
            gpu.fan = read_sysfs_u64(&hw.join("fan1_input"));
            gpu.watts = read_sysfs_f32(&hw.join("power1_average"))
                .or_else(|| read_sysfs_f32(&hw.join("power1_input")))
                .filter(|v| *v >= 0.)
                .map(|v| v / 1_000_000.);
            gpu.clock = read_sysfs_u64(&hw.join("freq1_input")).map(|v| v / 1_000_000);
        }
        gpu.clock = gpu
            .clock
            .or_else(|| read_active_dpm_clock(&dev.join("pp_dpm_sclk")))
            .or_else(|| read_sysfs_u64(&self.card_path.join("gt_cur_freq_mhz")));
    }
}
fn read_sysfs_string(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn read_sysfs_u64(path: &Path) -> Option<u64> {
    read_sysfs_string(path)?.parse().ok()
}

fn read_sysfs_f32(path: &Path) -> Option<f32> {
    read_sysfs_string(path)?
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite())
}

/// Parse pp_dpm_sclk/pp_dpm_mclk: find the line with '*' and extract MHz
fn read_active_dpm_clock(path: &Path) -> Option<u64> {
    let content = fs::read_to_string(path).ok()?;
    for line in content.lines() {
        if line.contains('*') {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 2 {
                let freq_str = parts[1].trim_end_matches("Mhz").trim_end_matches("MHz");
                return freq_str.parse().ok();
            }
        }
    }
    None
}

// Linux sysfs GPU discovery types and functions

pub(super) struct SysfsGpuDiscovery {
    pub priority: super::Priority,
    id: String,
    card_path: PathBuf,
    hwmon_path: Option<PathBuf>,
    name: String,
}

fn discover_amd_gpus_in(drm_path: &Path) -> Vec<SysfsGpuDiscovery> {
    discover_sysfs_gpus_in(drm_path, "0x1002", "AMD")
}

fn discover_intel_gpus_in(drm_path: &Path) -> Vec<SysfsGpuDiscovery> {
    discover_sysfs_gpus_in(drm_path, "0x8086", "Intel")
}

fn discover_sysfs_gpus_in(
    drm_path: &Path,
    expected_vendor: &str,
    vendor_label: &str,
) -> Vec<SysfsGpuDiscovery> {
    let mut devices = Vec::new();

    if !drm_path.exists() {
        return devices;
    }

    let entries = match fs::read_dir(drm_path) {
        Ok(e) => e,
        Err(_) => return devices,
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name
            .strip_prefix("card")
            .is_some_and(|n| n.parse::<u32>().is_ok())
        {
            continue;
        }

        let card_path = entry.path();
        let device_path = card_path.join("device");

        let vendor = read_sysfs_string(&device_path.join("vendor"));
        match vendor.as_deref() {
            Some(vendor) if vendor.eq_ignore_ascii_case(expected_vendor) => {}
            _ => continue,
        }

        let pci_id =
            read_sysfs_string(&device_path.join("device")).unwrap_or_else(|| "unknown".to_string());

        let gpu_name = read_gpu_name(&device_path, vendor_label)
            .unwrap_or_else(|| format!("{vendor_label} GPU ({pci_id})"));

        let hwmon_path = find_hwmon_path(&device_path);

        let id = sysfs_id(&card_path);
        let priority = if expected_vendor == "0x1002" {
            super::Priority::Amd(std::cmp::Reverse(
                read_sysfs_u64(&device_path.join("mem_info_vram_total")).unwrap_or_default(),
            ))
        } else {
            super::Priority::Intel
        };
        devices.push(SysfsGpuDiscovery {
            priority,
            id,
            card_path,
            hwmon_path,
            name: gpu_name,
        });
    }

    devices
}

fn read_gpu_name(device_path: &Path, vendor_label: &str) -> Option<String> {
    let uevent = read_sysfs_string(&device_path.join("uevent"))?;
    for line in uevent.lines() {
        if line.starts_with("PCI_SLOT_NAME=") || line.starts_with("DRIVER=") {
            continue;
        }
        if let Some(name) = line.strip_prefix("PCI_ID=") {
            return Some(format!("{vendor_label} GPU [{name}]"));
        }
    }
    None
}

fn find_hwmon_path(device_path: &Path) -> Option<PathBuf> {
    let hwmon_dir = device_path.join("hwmon");
    if !hwmon_dir.exists() {
        return None;
    }

    let entries = fs::read_dir(&hwmon_dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.join("temp1_input").exists() || path.join("power1_average").exists() {
            return Some(path);
        }
    }

    fs::read_dir(&hwmon_dir)
        .ok()?
        .flatten()
        .next()
        .map(|e| e.path())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{discover_amd_gpus_in, discover_intel_gpus_in};

    #[test]
    fn amd_sysfs_fixture_discovers_gpu_and_hwmon() {
        let root = temp_fixture_dir("amd_sysfs");
        let drm = root.join("drm");
        let device = drm.join("card0").join("device");
        let hwmon = device.join("hwmon").join("hwmon0");
        fs::create_dir_all(&hwmon).expect("create fixture directories");
        fs::write(device.join("vendor"), "0x1002\n").expect("write vendor");
        fs::write(device.join("mem_info_vram_total"), "8589934592").unwrap();
        fs::write(device.join("device"), "0x744c\n").expect("write device");
        fs::write(device.join("uevent"), "PCI_ID=1002:744C\n").expect("write uevent");
        fs::write(hwmon.join("temp1_input"), "42000\n").expect("write hwmon");

        let devices = discover_amd_gpus_in(&drm);

        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].card_path, drm.join("card0"));
        assert_eq!(devices[0].hwmon_path, Some(hwmon));
        assert_eq!(devices[0].name, "AMD GPU [1002:744C]");
        assert_eq!(
            devices[0].priority,
            super::super::Priority::Amd(std::cmp::Reverse(8 << 30))
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn amd_sysfs_fixture_ignores_non_amd_gpu() {
        let root = temp_fixture_dir("non_amd_sysfs");
        let drm = root.join("drm");
        let device = drm.join("card0").join("device");
        fs::create_dir_all(&device).expect("create fixture directories");
        fs::write(device.join("vendor"), "0x8086\n").expect("write vendor");

        let devices = discover_amd_gpus_in(&drm);

        assert!(devices.is_empty());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn intel_sysfs_fixture_discovers_gpu_and_hwmon() {
        let root = temp_fixture_dir("intel_sysfs");
        let drm = root.join("drm");
        let device = drm.join("card1").join("device");
        let hwmon = device.join("hwmon").join("hwmon1");
        fs::create_dir_all(&hwmon).expect("create fixture directories");
        fs::write(device.join("vendor"), "0x8086\n").expect("write vendor");
        fs::write(device.join("device"), "0x56a0\n").expect("write device");
        fs::write(device.join("uevent"), "PCI_ID=8086:56A0\n").expect("write uevent");
        fs::write(hwmon.join("temp1_input"), "41000\n").expect("write hwmon");

        let devices = discover_intel_gpus_in(&drm);

        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].card_path, drm.join("card1"));
        assert_eq!(devices[0].hwmon_path, Some(hwmon));
        assert_eq!(devices[0].name, "Intel GPU [8086:56A0]");
        assert_eq!(devices[0].priority, super::super::Priority::Intel);

        let _ = fs::remove_dir_all(root);
    }

    fn temp_fixture_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "rust_top_{name}_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ))
    }
}

#[cfg(test)]
#[test]
fn same_name_uses_distinct_slots_and_missing_activity_is_not_zero() {
    let temp = tempfile::tempdir().unwrap();
    for i in 0..2 {
        let device = temp.path().join(format!("card{i}/device"));
        fs::create_dir_all(&device).unwrap();
        fs::write(device.join("vendor"), "0x1002").unwrap();
        fs::write(
            device.join("uevent"),
            format!("PCI_ID=1002:744C\nPCI_SLOT_NAME=0000:0{i}:00.0\n"),
        )
        .unwrap();
    }
    let cards = discover_amd_gpus_in(temp.path());
    assert_eq!(cards[0].name, cards[1].name);
    assert_ne!(cards[0].id, cards[1].id);
    let mut gpu = Gpu::default();
    cards[0].read(&mut gpu);
    assert!(gpu.busy.is_none() && gpu.vram.is_none());
    let device = cards[0].card_path.join("device");
    fs::write(device.join("gpu_busy_percent"), "0").unwrap();
    cards[0].read(&mut gpu);
    assert_eq!(gpu.busy, Some(0.));
    fs::write(device.join("uevent"), "PCI_SLOT_NAME=0000:23:00.0").unwrap();
    let mut changed = Gpu::default();
    cards[0].read(&mut changed);
    assert!(changed.busy.is_none());
}
