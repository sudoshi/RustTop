//! Windows performance counter query. Wildcard instances are retrieved as
//! one bounded, aligned buffer. Counter errors are missing readings.
use std::{mem::size_of, ptr::null_mut};
use windows_sys::Win32::System::Performance::*;

pub(super) struct Query {
    handle: PDH_HQUERY,
    counters: Vec<PDH_HCOUNTER>,
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: open constructed this query. It owns every counter in it.
        unsafe {
            PdhCloseQuery(self.handle);
        }
    }
}

impl Query {
    pub fn open(paths: &[&str]) -> Option<Self> {
        let mut handle = null_mut();
        // SAFETY: null data source requests the local machine. handle is writable.
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut handle) } != 0 {
            return None;
        }
        let mut query = Self {
            handle,
            counters: vec![],
        };
        for path in paths {
            let name: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let mut counter = null_mut();
            // SAFETY: the path is NUL terminated, and storage for the returned
            // handle lives through the call. A failed counter retains its slot.
            if unsafe { PdhAddEnglishCounterW(handle, name.as_ptr(), 0, &mut counter) } != 0 {
                counter = null_mut();
            }
            query.counters.push(counter);
        }
        if query.counters.iter().all(|c| c.is_null()) {
            return None;
        }
        query.sample();
        Some(query)
    }

    pub fn sample(&mut self) -> bool {
        // SAFETY: the live query is only used on its owner thread.
        unsafe { PdhCollectQueryData(self.handle) == 0 }
    }

    pub fn values(&self, index: usize) -> Vec<(String, f64)> {
        type Item = PDH_FMT_COUNTERVALUE_ITEM_W;
        let Some(&counter) = self.counters.get(index).filter(|p| !p.is_null()) else {
            return vec![];
        };
        let (mut bytes, mut count) = (0u32, 0u32);
        // SAFETY: null buffer and zero bytes perform PDH's size probe.
        if unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                null_mut(),
            )
        } != PDH_MORE_DATA
            || !(1..=8 * 1024 * 1024).contains(&bytes)
        {
            return vec![];
        }
        let mut storage = vec![Item::default(); (bytes as usize).div_ceil(size_of::<Item>())];
        // SAFETY: the typed allocation is aligned and holds at least 'bytes'
        // bytes. Discard a changed-size result and try again next sample.
        if unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                storage.as_mut_ptr(),
            )
        } != 0
            || count as usize > storage.len()
        {
            return vec![];
        }
        let begin = storage.as_ptr() as usize;
        let end = begin + storage.len() * size_of::<Item>();
        let mut result = Vec::new();
        for item in &storage[..count as usize] {
            let start = item.szName as usize;
            if !(begin..end).contains(&start)
                || !start.is_multiple_of(2)
                || !matches!(
                    item.FmtValue.CStatus,
                    PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA
                )
            {
                continue;
            }
            // SAFETY: PDH points into this same allocation and we checked bounds
            // and alignment above. Read only through its terminating NUL.
            let mut len = 0;
            let limit = ((end - start) / 2).min(2048);
            while len < limit && unsafe { *item.szName.add(len) } != 0 {
                len += 1;
            }
            if len == limit {
                continue;
            }
            // SAFETY: length was bounded above. PDH_FMT_DOUBLE selected the union field.
            let name = unsafe { std::slice::from_raw_parts(item.szName, len) };
            let value = unsafe { item.FmtValue.Anonymous.doubleValue };
            if value.is_finite() {
                result.push((String::from_utf16_lossy(name), value));
            }
        }
        result
    }
}

#[test]
#[ignore = "requires the Windows process performance counter provider"]
fn wildcard_query_finds_the_current_process() {
    // Exercise the same English wildcard paths and formatted arrays as GPU
    // and thermal counters, even on a VM without a graphics driver.
    let mut query = Query::open(&[r"\Process(*)\ID Process"]).expect("process counter");
    assert!(query.sample());
    let rows = query.values(0);
    assert!(rows
        .iter()
        .any(|(name, pid)| !name.is_empty() && *pid == f64::from(std::process::id())));
    assert!(query.values(1).is_empty());
}
