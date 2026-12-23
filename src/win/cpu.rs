//! Processor topology, CPUID and busy time.
use crate::util::{u16_at, u32_at, u64_at};
use serde::Serialize;
use std::arch::x86_64::{__cpuid, __cpuid_count, __get_cpuid_max};
use windows::Win32::System::SystemInformation::{GetLogicalProcessorInformationEx, RelationAll};
use windows::Win32::System::Threading::GetActiveProcessorCount;

#[link(name = "ntdll")]
extern "system" {
    pub fn NtQuerySystemInformation(class: i32, buf: *mut u8, len: u32, needed: *mut u32) -> i32;
}

#[derive(Clone, Debug, Serialize)]
pub struct Core {
    pub efficiency_class: u8,
    pub threads: u32,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Cache {
    pub level: u8,
    pub kind: &'static str,
    pub size: u32,
    pub ways: u8,
    pub line: u16,
    pub shared_by_threads: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Topology {
    pub packages: u32,
    pub cores: Vec<Core>,
    pub caches: Vec<Cache>,
}

pub fn topology() -> Topology {
    let mut len = 0u32;
    let mut b;
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationAll, None, &mut len);
        b = vec![0u8; len as usize];
        if GetLogicalProcessorInformationEx(RelationAll, Some(b.as_mut_ptr() as _), &mut len).is_err() {
            return Topology::default();
        }
    }
    parse_topology(&b[..len as usize])
}

fn parse_topology(b: &[u8]) -> Topology {
    let (mut i, mut t) = (0, Topology::default());
    while let (Some(rel), Some(size)) = (u32_at(b, i), u32_at(b, i + 4)) {
        if size < 8 || i + size as usize > b.len() {
            break;
        }
        let mask = |o: usize| u64_at(b, i + o).unwrap_or(0).count_ones();
        match rel {
            0 => t.cores.push(Core { efficiency_class: b[i + 9], threads: mask(32) }),
            2 => t.caches.push(Cache {
                level: b[i + 8],
                ways: b[i + 9],
                line: u16_at(b, i + 10).unwrap_or(0),
                size: u32_at(b, i + 12).unwrap_or(0),
                kind: ["Unified", "Instruction", "Data", "Trace"][(b[i + 16] & 3) as usize],
                shared_by_threads: mask(40),
            }),
            3 => t.packages += 1,
            _ => {}
        }
        i += size as usize;
    }
    t
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CpuId {
    pub vendor: String,
    pub brand: String,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    pub base_mhz: Option<u32>,
    pub max_mhz: Option<u32>,
    pub bus_mhz: Option<u32>,
    pub hybrid: bool,
    pub hypervisor: Option<String>,
    pub features: Vec<&'static str>,
}

pub fn cpuid() -> CpuId {
    let regs = |a: u32, c: u32| __cpuid_count(a, c);
    let bytes = |v: &[u32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let text = |v: &[u32]| String::from_utf8_lossy(&bytes(v)).trim_matches(['\0', ' ']).to_string();
    let (max, _) = __get_cpuid_max(0);
    let (max_ext, _) = __get_cpuid_max(0x8000_0000);
    let l0 = __cpuid(0);
    let l1 = __cpuid(1);
    let l7 = if max >= 7 { regs(7, 0) } else { __cpuid(0x4FFF_FFFF) };
    let l7 = if max >= 7 { Some(l7) } else { None };
    let mut out = CpuId { vendor: text(&[l0.ebx, l0.edx, l0.ecx]), ..Default::default() };
    let (bf, bm) = ((l1.eax >> 8) & 15, (l1.eax >> 4) & 15);
    out.family = if bf == 15 { bf + ((l1.eax >> 20) & 255) } else { bf };
    out.model = if bf == 6 || bf == 15 { bm + (((l1.eax >> 16) & 15) << 4) } else { bm };
    out.stepping = l1.eax & 15;
    if max_ext >= 0x8000_0004 {
        let b: Vec<u32> = (2..=4).flat_map(|i| {
            let r = __cpuid(0x8000_0000 + i);
            [r.eax, r.ebx, r.ecx, r.edx]
        }).collect();
        out.brand = text(&b).split_whitespace().collect::<Vec<_>>().join(" ");
    }
    if max >= 0x16 && out.vendor == "GenuineIntel" {
        let r = __cpuid(0x16);
        let f = |v: u32| Some(v & 0xFFFF).filter(|&v| v > 0);
        (out.base_mhz, out.max_mhz, out.bus_mhz) = (f(r.eax), f(r.ebx), f(r.ecx));
    }
    if l1.ecx >> 31 & 1 == 1 {
        let h = __cpuid(0x4000_0000);
        out.hypervisor = Some(text(&[h.ebx, h.ecx, h.edx]));
    }
    let mut add = |on: bool, name: &'static str| {
        if on {
            out.features.push(name)
        }
    };
    let bit = |v: u32, n: u32| v >> n & 1 == 1;
    add(bit(l1.edx, 26), "SSE2");
    add(bit(l1.ecx, 0), "SSE3");
    add(bit(l1.ecx, 9), "SSSE3");
    add(bit(l1.ecx, 19), "SSE4.1");
    add(bit(l1.ecx, 20), "SSE4.2");
    add(bit(l1.ecx, 25), "AES");
    add(bit(l1.ecx, 28), "AVX");
    add(bit(l1.ecx, 12), "FMA3");
    if let Some(r) = l7 {
        add(bit(r.ebx, 5), "AVX2");
        add(bit(r.ebx, 16), "AVX-512F");
        add(bit(r.ebx, 29), "SHA");
        add(bit(r.ecx, 8), "GFNI");
        add(bit(r.edx, 24), "AMX");
        out.hybrid = bit(r.edx, 15);
        if r.eax >= 1 {
            let r1 = regs(7, 1);
            if bit(r1.eax, 4) {
                out.features.push("AVX-VNNI");
            }
        }
    }
    out
}

/// (idle, kernel including idle, user) per logical processor, in 100 ns units.
pub fn times() -> Vec<(u64, u64, u64)> {
    let n = unsafe { GetActiveProcessorCount(0xFFFF) } as usize;
    let mut b = vec![0u8; 48 * n];
    let st = unsafe { NtQuerySystemInformation(8, b.as_mut_ptr(), b.len() as u32, std::ptr::null_mut()) };
    if st != 0 {
        return vec![];
    }
    (0..n)
        .map(|i| {
            let g = |o| u64_at(&b, i * 48 + o).unwrap_or(0);
            (g(0), g(8), g(16))
        })
        .collect()
}

/// Busy percent per logical processor between two samples.
pub fn load(a: &[(u64, u64, u64)], b: &[(u64, u64, u64)]) -> Vec<f64> {
    a.iter()
        .zip(b)
        .map(|(x, y)| {
            let total = (y.1 + y.2).saturating_sub(x.1 + x.2);
            let idle = y.0.saturating_sub(x.0).min(total);
            if total == 0 { 0.0 } else { ((1.0 - idle as f64 / total as f64) * 1000.0).round() / 10.0 }
        })
        .collect()
}

/// Marketing-free architecture name from the CPUID family and model.
pub fn codename(vendor: &str, family: u32, model: u32) -> Option<&'static str> {
    Some(match (vendor, family, model) {
        ("GenuineIntel", 6, 0x3C | 0x3F | 0x45 | 0x46) => "Haswell",
        ("GenuineIntel", 6, 0x3D | 0x47 | 0x4F | 0x56) => "Broadwell",
        ("GenuineIntel", 6, 0x4E | 0x5E) => "Skylake",
        ("GenuineIntel", 6, 0x55) => "Skylake-X / Cascade Lake",
        ("GenuineIntel", 6, 0x8E | 0x9E) => "Kaby Lake / Coffee Lake",
        ("GenuineIntel", 6, 0xA5 | 0xA6) => "Comet Lake",
        ("GenuineIntel", 6, 0x7D | 0x7E) => "Ice Lake",
        ("GenuineIntel", 6, 0x8C | 0x8D) => "Tiger Lake",
        ("GenuineIntel", 6, 0xA7) => "Rocket Lake",
        ("GenuineIntel", 6, 0x97 | 0x9A) => "Alder Lake",
        ("GenuineIntel", 6, 0xBE) => "Alder Lake-N",
        ("GenuineIntel", 6, 0xB7 | 0xBA | 0xBF) => "Raptor Lake",
        ("GenuineIntel", 6, 0xAA | 0xAC) => "Meteor Lake",
        ("GenuineIntel", 6, 0xBD) => "Lunar Lake",
        ("GenuineIntel", 6, 0xC5 | 0xC6 | 0xB5) => "Arrow Lake",
        ("GenuineIntel", 6, 0xCC) => "Panther Lake",
        ("AuthenticAMD", 0x17, 0x01 | 0x11) => "Zen",
        ("AuthenticAMD", 0x17, 0x08 | 0x18) => "Zen+",
        ("AuthenticAMD", 0x17, _) => "Zen 2",
        ("AuthenticAMD", 0x19, 0x00..=0x0F | 0x20..=0x5F) => "Zen 3",
        ("AuthenticAMD", 0x19, _) => "Zen 4",
        ("AuthenticAMD", 0x1A, _) => "Zen 5",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_is_a_real_delta() {
        let a = [(100, 200, 100), (0, 0, 0)];
        let b = [(150, 260, 140), (100, 100, 0)];
        assert_eq!(load(&a, &b), vec![50.0, 0.0]);
        assert_eq!(load(&a, &a), vec![0.0, 0.0]);
    }

    #[test]
    fn this_cpu_is_consistent() {
        let t = topology();
        let id = cpuid();
        assert!(!id.brand.is_empty() && !t.cores.is_empty());
        let threads: u32 = t.cores.iter().map(|c| c.threads).sum();
        assert_eq!(threads as usize, times().len());
    }
}
