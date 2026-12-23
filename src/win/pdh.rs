//! Performance counters by their English names, so any Windows language works.
use crate::util::{from_wide_ptr, wide};
use std::collections::HashMap;
use windows::core::PCWSTR;
use windows::Win32::System::Performance::*;

/// Double result, not clipped at 100 (turbo reads above 100 %).
const FMT: PDH_FMT = PDH_FMT(0x200 | 0x8000);

pub struct Pdh {
    query: PDH_HQUERY,
    counters: HashMap<&'static str, PDH_HCOUNTER>,
}

// The query is only touched behind the owner's lock.
unsafe impl Send for Pdh {}

impl Pdh {
    pub fn new(paths: &[&'static str]) -> Pdh {
        let mut p = Pdh { query: PDH_HQUERY::default(), counters: HashMap::new() };
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut p.query) == 0 {
                for path in paths {
                    let mut c = PDH_HCOUNTER::default();
                    if PdhAddEnglishCounterW(p.query, PCWSTR(wide(path).as_ptr()), 0, &mut c) == 0 {
                        p.counters.insert(path, c);
                    }
                }
                PdhCollectQueryData(p.query);
            }
        }
        p
    }

    pub fn collect(&self) {
        unsafe {
            PdhCollectQueryData(self.query);
        }
    }

    pub fn get(&self, path: &str) -> Option<f64> {
        let c = self.counters.get(path)?;
        let mut v = PDH_FMT_COUNTERVALUE::default();
        unsafe {
            (PdhGetFormattedCounterValue(*c, FMT, None, &mut v) == 0 && v.CStatus <= 1).then(|| v.Anonymous.doubleValue)
        }
    }

    /// Every instance of a wildcard counter.
    pub fn all(&self, path: &str) -> Vec<(String, f64)> {
        let Some(c) = self.counters.get(path) else { return vec![] };
        unsafe {
            let (mut size, mut n) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(*c, FMT, &mut size, &mut n, None);
            if size == 0 {
                return vec![];
            }
            // u64 storage keeps the item structs aligned
            let mut b = vec![0u64; (size as usize).div_ceil(8)];
            let items = b.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(*c, FMT, &mut size, &mut n, Some(items)) != 0 {
                return vec![];
            }
            std::slice::from_raw_parts(items, n as usize)
                .iter()
                .filter(|i| i.FmtValue.CStatus <= 1)
                .map(|i| (from_wide_ptr(i.szName.0), i.FmtValue.Anonymous.doubleValue))
                .collect()
        }
    }
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

/// One-shot read of counters that do not need two samples.
pub fn once(path: &'static str) -> Vec<(String, f64)> {
    let p = Pdh::new(&[path]);
    let v = p.all(path);
    if !v.is_empty() {
        return v;
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
    p.collect();
    p.all(path)
}
