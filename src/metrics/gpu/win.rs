//! Match DXGI adapters and performance counters by LUID. A LUID lasts for
//! the Windows boot session. Instance order and model names are not identities.
use super::Gpu;
#[cfg(windows)]
use crate::metrics::pdh::Query;
use std::collections::HashMap;

#[cfg(windows)]
pub(super) struct Counters {
    query: Query,
}

#[cfg(windows)]
pub(super) fn discover(found: &mut Vec<(Gpu, super::Source)>) -> Option<Counters> {
    use super::Source;
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
    };
    // SAFETY: DXGI initializes the returned COM interface and the generated
    // wrappers release it on this thread. No adapter pointer escapes discovery.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1().ok()? };
    let nvml = found
        .iter()
        .any(|(_, src)| matches!(src, Source::Nvidia { .. }));
    let mut added = 0;
    for index in 0..super::MAX_DEVICES as u32 {
        // SAFETY: the live factory owns the adapter list. The binding handles HRESULTs.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: the adapter is retained for the lifetime of this call.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0
            || (desc.VendorId == 0x10de && nvml)
        {
            continue;
        }
        let n = desc
            .Description
            .iter()
            .position(|&x| x == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..n]);
        let luid = (desc.AdapterLuid.HighPart as u64) << 32 | desc.AdapterLuid.LowPart as u64;
        found.push((
            Gpu {
                id: format!("dxgi:{luid:016x}"),
                name,
                ..Default::default()
            },
            Source::Windows {
                luid,
                capacity: desc.DedicatedVideoMemory as u64,
            },
        ));
        added += 1;
    }
    if added == 0 {
        return None;
    }
    let query = Query::open(&[
        r"\GPU Engine(*)\Utilization Percentage",
        r"\GPU Adapter Memory(*)\Dedicated Usage",
    ])?;
    Some(Counters { query })
}

#[cfg(windows)]
impl Counters {
    pub fn collect(&mut self) -> HashMap<u64, Reading> {
        if !self.query.sample() {
            return HashMap::new();
        }
        readings(self.query.values(0), self.query.values(1))
    }
}

#[derive(Default)]
pub(super) struct Reading {
    engines: HashMap<(u32, u32), f64>,
    used: Option<u64>,
}

impl Reading {
    pub fn apply(&self, gpu: &mut Gpu, capacity: u64) {
        // PID-level counters for a single engine are additive. Distinct
        // engines can run concurrently, so report the busiest one.
        gpu.busy = self
            .engines
            .values()
            .copied()
            .reduce(f64::max)
            .map(|v| v.min(100.) as f32);
        gpu.vram = self
            .used
            .filter(|_| capacity > 0)
            .map(|used| (used, capacity));
    }
}

fn adapter(instance: &str) -> Option<(u64, u32)> {
    let mut parts = instance.split_once("luid_")?.1.split('_');
    let hex = |part: &str| u32::from_str_radix(part.strip_prefix("0x")?, 16).ok();
    let high = hex(parts.next()?)?;
    let low = hex(parts.next()?)?;
    if parts.next()? != "phys" {
        return None;
    }
    Some((
        (high as u64) << 32 | low as u64,
        parts.next()?.parse().ok()?,
    ))
}

fn readings(engines: Vec<(String, f64)>, memory: Vec<(String, f64)>) -> HashMap<u64, Reading> {
    let mut by_id = HashMap::<u64, Reading>::new();
    for (instance, load) in engines {
        if !(0. ..=100.).contains(&load) {
            continue;
        }
        let Some((luid, physical)) = adapter(&instance) else {
            continue;
        };
        let Some(index) = instance
            .split_once("_eng_")
            .and_then(|(_, s)| s.split('_').next()?.parse().ok())
        else {
            continue;
        };
        *by_id
            .entry(luid)
            .or_default()
            .engines
            .entry((physical, index))
            .or_default() += load;
    }
    for (instance, bytes) in memory {
        if !bytes.is_finite() || bytes < 0. {
            continue;
        }
        let Some((luid, _)) = adapter(&instance) else {
            continue;
        };
        let used = by_id.entry(luid).or_default().used.get_or_insert(0);
        *used = used.saturating_add(bytes as u64);
    }
    by_id
}

#[cfg(test)]
#[test]
fn busiest_engine_is_separate_per_adapter_and_physical_index() {
    let counter = |pid, id, phys, idx, v| {
        (
            format!("pid_{pid}_luid_0x00000001_0x{id:08x}_phys_{phys}_eng_{idx}_engtype_3D"),
            v,
        )
    };
    let values = readings(
        vec![
            counter(1, 9, 0, 1, 40.),
            counter(2, 9, 0, 1, 22.),
            counter(1, 9, 0, 2, 58.),
            counter(1, 9, 1, 1, 33.),
            counter(1, 4, 0, 1, 90.),
            counter(3, 9, 0, 2, f64::NAN),
            ("noise".into(), 92.),
        ],
        vec![("luid_0x00000001_0x00000009_phys_0".into(), 3000.)],
    );
    let mut gpu = Gpu::default();
    values[&0x1_00000009].apply(&mut gpu, 4000);
    assert_eq!(gpu.busy, Some(62.));
    assert_eq!(gpu.vram, Some((3000, 4000)));
    values[&0x1_00000004].apply(&mut gpu, 0);
    assert_eq!(gpu.busy, Some(90.));
    assert!(gpu.vram.is_none());
}
