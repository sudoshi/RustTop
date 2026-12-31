//! IOAccelerator can list the same registry entry more than once. Read one
//! snapshot per tick and join by registry ID, never by display name or order.
use super::Gpu;
use std::collections::BTreeMap;

fn integer(dict: &str, key: &str) -> Option<u64> {
    let start = dict.split_once(&format!("\"{key}\"="))?.1;
    start.split([',', '}']).next()?.trim().parse().ok()
}

fn parse(text: &str, capacity: Option<u64>) -> BTreeMap<String, Gpu> {
    let mut devices = BTreeMap::new();
    for block in text.split("+-o ").skip(1) {
        let Some((header, body)) = block.split_once('\n') else {
            continue;
        };
        let Some((_, address)) = header.split_once(", id 0x") else {
            continue;
        };
        let Ok(address) = u64::from_str_radix(address.split(',').next().unwrap_or(""), 16) else {
            continue;
        };
        let id = format!("ioreg:{address:x}");
        if devices.contains_key(&id) {
            continue;
        }
        // Ignore the accumulated dictionary and nested accelerator children.
        let Some(perf) = body.lines().find_map(|l| {
            l.split_once("\"PerformanceStatistics\" = {")
                .map(|(_, p)| p)
        }) else {
            continue;
        };
        let name = body
            .lines()
            .find_map(|s| {
                s.split_once("\"model\" = \"")?
                    .1
                    .split_once('"')
                    .map(|(v, _)| v)
            })
            .unwrap_or_else(|| header.split_whitespace().next().unwrap_or("GPU"));
        let n = |key: &str| integer(perf, key);
        let device = Gpu {
            id: id.clone(),
            name: name.into(),
            busy: n("GPU Activity(%)")
                .or_else(|| n("Device Utilization %"))
                .and_then(|v| super::percent(v as f32)),
            temp: n("Temperature(C)").filter(|v| *v <= 150).map(|v| v as f32),
            watts: n("Total Power(W)").map(|v| v as f32),
            clock: n("Core Clock(MHz)"),
            fan: n("Fan Speed(RPM)"),
            vram: n("inUseVidMemoryBytes").zip(capacity),
            shared_bytes: n("In use system memory"),
            ..Default::default()
        };
        devices.insert(id, device);
    }
    devices
}

#[cfg(target_os = "macos")]
fn ioreg() -> String {
    std::process::Command::new("/usr/sbin/ioreg")
        .args(["-r", "-c", "IOAccelerator", "-d", "1", "-l", "-w", "0"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn capacity(s: &str) -> Option<u64> {
    let mut parts = s.split_whitespace();
    let n = parts.next()?.parse::<u64>().ok()?;
    let scale = match parts.next()?.to_ascii_uppercase().as_str() {
        "GB" | "GIB" => 1 << 30,
        "MB" | "MIB" => 1 << 20,
        "TB" | "TIB" => 1 << 40,
        _ => return None,
    };
    n.checked_mul(scale).filter(|&v| v > 0)
}

#[cfg(target_os = "macos")]
pub(super) fn discover() -> (Vec<Gpu>, Option<u64>) {
    let mut devices: Vec<_> = parse(&ioreg(), None)
        .into_values()
        .take(super::MAX_DEVICES)
        .collect();
    let mut total = None;
    // A single unambiguous match is required for profiler metadata.
    if devices.len() == 1 {
        if let Some(text) = std::process::Command::new("/usr/sbin/system_profiler")
            .arg("SPDisplaysDataType")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
        {
            let mut names = text
                .lines()
                .filter_map(|l| l.trim().strip_prefix("Chipset Model:"));
            if let (Some(name), None) = (names.next(), names.next()) {
                devices[0].name = name.trim().into();
                total = text
                    .lines()
                    .find_map(|l| capacity(l.trim().strip_prefix("VRAM (Total):")?));
            }
        }
    }
    (devices, total)
}

#[cfg(target_os = "macos")]
pub(super) fn refresh(devices: &mut [Gpu], capacity: Option<u64>) {
    let mut readings = parse(&ioreg(), capacity);
    for gpu in devices {
        let mut current = readings.remove(&gpu.id).unwrap_or_default();
        current.name = std::mem::take(&mut gpu.name);
        current.id = std::mem::take(&mut gpu.id);
        *gpu = current;
    }
}

#[cfg(test)]
#[test]
fn registry_ids_deduplicate_nodes_and_keep_unified_memory_distinct() {
    let first = r#"+-o AppleGPU <class AGX, id 0x42, active>
      "PerformanceStatisticsAccum" = {"Device Utilization %"=90}
      "PerformanceStatistics" = {"In use system memory"=4234,"Device Utilization %"=37}
"#;
    let second = r#"+-o AppleGPU <class AGX, id 0x31, active>
      "PerformanceStatistics" = {"Device Utilization %"=-1,"Temperature(C)"=52}
"#;
    for raw in [
        format!("{first}{first}{second}"),
        format!("{second}{first}"),
    ] {
        let g = parse(&raw, None);
        assert_eq!(g.len(), 2);
        assert_eq!(g["ioreg:42"].busy, Some(37.));
        assert_eq!(g["ioreg:42"].shared_bytes, Some(4234));
        assert!(g["ioreg:42"].vram.is_none());
        assert_eq!(g["ioreg:31"].temp, Some(52.));
        assert!(g["ioreg:31"].busy.is_none());
    }
}
