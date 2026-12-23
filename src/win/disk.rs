//! Drive health and identity through storage query IOCTLs. The device is opened
//! with no read or write rights at all, so data on the drive cannot be touched.
use super::{ioctl, open_device, Access, Handle};
use crate::util::{u16_at, u32_at};
use serde::Serialize;

const STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;

fn open(index: u32) -> Option<Handle> {
    open_device(&format!(r"\\.\PhysicalDrive{index}"), Access::Query)
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct NvmeHealth {
    pub critical_warning: u8,
    pub temperature_c: i64,
    pub available_spare_pct: u8,
    pub spare_threshold_pct: u8,
    pub percentage_used: u8,
    pub bytes_read: u64,
    pub bytes_written: u64,
    pub host_reads: u64,
    pub host_writes: u64,
    pub busy_minutes: u64,
    pub power_cycles: u64,
    pub power_on_hours: u64,
    pub unsafe_shutdowns: u64,
    pub media_errors: u64,
    pub error_log_entries: u64,
    pub minutes_above_warning_temp: u32,
    pub minutes_above_critical_temp: u32,
    pub sensors_c: Vec<i64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct NvmeIdentity {
    pub model: String,
    pub serial: String,
    pub firmware: String,
    pub nvme_version: Option<String>,
    pub warning_temp_c: Option<i64>,
    pub critical_temp_c: Option<i64>,
    pub total_capacity: Option<u64>,
}

/// STORAGE_PROPERTY_QUERY + STORAGE_PROTOCOL_SPECIFIC_DATA for NVMe.
fn nvme_page(h: &Handle, property: u32, data_type: u32, value: u32, len: u32) -> Option<Vec<u8>> {
    let mut q = vec![];
    for v in [property, 0, 3, data_type, value, 0, 40, len, 0, 0, 0, 0] {
        q.extend_from_slice(&(v as u32).to_le_bytes());
    }
    let out = ioctl(h, STORAGE_QUERY_PROPERTY, &q, 48 + len as usize)?;
    (out.len() >= 48 + len as usize).then(|| out[48..48 + len as usize].to_vec())
}

pub fn nvme_health(index: u32) -> Option<NvmeHealth> {
    parse_health(&nvme_page(&open(index)?, 50, 2, 2, 512)?)
}

fn parse_health(d: &[u8]) -> Option<NvmeHealth> {
    // 128-bit counters; real drives never exceed 64 bits, so saturate instead of failing
    let big = |o: usize| {
        let v = u128::from_le_bytes(d.get(o..o + 16)?.try_into().ok()?);
        Some(u64::try_from(v).unwrap_or(u64::MAX))
    };
    let kelvin = u16_at(d, 1)? as i64;
    if kelvin == 0 || d.len() < 216 {
        return None; // zeros or a short page mean the driver answered without data
    }
    Some(NvmeHealth {
        critical_warning: d[0],
        temperature_c: kelvin - 273,
        available_spare_pct: d[3],
        spare_threshold_pct: d[4],
        percentage_used: d[5],
        bytes_read: big(32)?.saturating_mul(512_000),
        bytes_written: big(48)?.saturating_mul(512_000),
        host_reads: big(64)?,
        host_writes: big(80)?,
        busy_minutes: big(96)?,
        power_cycles: big(112)?,
        power_on_hours: big(128)?,
        unsafe_shutdowns: big(144)?,
        media_errors: big(160)?,
        error_log_entries: big(176)?,
        minutes_above_warning_temp: u32_at(d, 192)?,
        minutes_above_critical_temp: u32_at(d, 196)?,
        sensors_c: (0..8).filter_map(|i| u16_at(d, 200 + i * 2)).filter(|&k| k > 0).map(|k| k as i64 - 273).collect(),
    })
}

pub fn nvme_identity(index: u32) -> Option<NvmeIdentity> {
    let d = nvme_page(&open(index)?, 49, 1, 1, 4096)?;
    let text = |a: usize, b: usize| String::from_utf8_lossy(&d[a..b]).trim_matches(['\0', ' ']).to_string();
    let ver = u32_at(&d, 80).filter(|&v| v != 0);
    let temp = |o| u16_at(&d, o).filter(|&k| k > 273).map(|k| k as i64 - 273);
    let model = text(24, 64);
    (!model.is_empty()).then(|| NvmeIdentity {
        model,
        serial: text(4, 24),
        firmware: text(64, 72),
        nvme_version: ver.map(|v| {
            let (a, b, c) = (v >> 16, v >> 8 & 255, v & 255);
            if c > 0 { format!("{a}.{b}.{c}") } else { format!("{a}.{b}") }
        }),
        warning_temp_c: temp(266),
        critical_temp_c: temp(268),
        total_capacity: Some(u64::from_le_bytes(d[280..288].try_into().unwrap())).filter(|&v| v > 0),
    })
}

/// Whether the drive accepts TRIM.
pub fn trim_supported(index: u32) -> Option<bool> {
    let out = ioctl(&open(index)?, STORAGE_QUERY_PROPERTY, &[8u32, 0, 0].map(u32::to_le_bytes).concat(), 64)?;
    out.get(8).map(|&b| b != 0)
}

/// Temperature from the storage stack, for drives without an NVMe health page.
pub fn temperature(index: u32) -> Option<i64> {
    let h = open(index)?;
    [52u32, 51].iter().find_map(|&p| {
        let out = ioctl(&h, STORAGE_QUERY_PROPERTY, &[p, 0, 0].map(u32::to_le_bytes).concat(), 1024)?;
        if u16_at(&out, 12)? == 0 {
            return None;
        }
        // STORAGE_TEMPERATURE_INFO starts at 24: index u16, temperature i16
        let t = u16_at(&out, 26)? as i16 as i64;
        (t > 0 && t < 150).then_some(t)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_real_health_page() {
        // First 176 bytes captured from an NVMe drive on the development PC.
        let hex = "004201640a020000000000000000000000000000000000000000000000000000ce65c90300000000000000000000000070ec54020000000000000000000000009c03471f00000000000000000000000046f28319000000000000000000000000fb82030000000000000000000000000001020000000000000000000000000000fb0e00000000000000000000000000005c00000000000000000000000000000000000000000000000000000000000000";
        let mut d: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect();
        d.resize(512, 0);
        let h = parse_health(&d).unwrap();
        assert_eq!((h.temperature_c, h.available_spare_pct, h.percentage_used), (49, 100, 2));
        assert_eq!((h.power_cycles, h.power_on_hours, h.unsafe_shutdowns, h.media_errors), (513, 3835, 92, 0));
        assert_eq!(h.bytes_written, 0x254EC70 * 512_000);
        assert!(h.sensors_c.is_empty());
    }

    #[test]
    fn rejects_empty_pages() {
        assert_eq!(parse_health(&[0; 512]), None);
        assert_eq!(parse_health(&[1, 2, 3]), None);
    }
}
