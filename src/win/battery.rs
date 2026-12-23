//! Battery capacity, wear and cycles straight from the battery driver.
use super::{ioctl, open_device, pnp, Access};
use crate::util::u32_at;
use serde::Serialize;
use windows::core::GUID;

const GUID_BATTERY: GUID = GUID::from_u128(0x72631e54_78a4_11d0_bcf7_00aa00b7b32a);
const QUERY_TAG: u32 = 0x0029_4040;
const QUERY_INFORMATION: u32 = 0x0029_4044;
const QUERY_STATUS: u32 = 0x0029_404C;
const UNKNOWN: u32 = 0xFFFF_FFFF;

#[derive(Clone, Debug, Serialize)]
pub struct Battery {
    pub chemistry: Option<String>,
    pub design_mwh: Option<u32>,
    pub full_mwh: Option<u32>,
    pub now_mwh: Option<u32>,
    pub cycles: Option<u32>,
    pub rate_mw: Option<i32>,
    pub voltage_mv: Option<u32>,
    pub charging: bool,
    /// Some batteries report percentages instead of real capacity.
    pub relative_units: bool,
}

pub fn list() -> Vec<Battery> {
    pnp::interfaces(&GUID_BATTERY).iter().filter_map(|p| read(p)).collect()
}

fn read(path: &str) -> Option<Battery> {
    let h = open_device(path, Access::ReadWrite)?; // the battery class driver requires it for queries
    let tag = u32_at(&ioctl(&h, QUERY_TAG, &0u32.to_le_bytes(), 4)?, 0).filter(|&t| t != 0)?;
    let q = [tag, 0, 0].map(u32::to_le_bytes).concat();
    let i = ioctl(&h, QUERY_INFORMATION, &q, 36)?;
    let some = |v: Option<u32>| v.filter(|&v| v != UNKNOWN && v > 0);
    let caps = u32_at(&i, 0)?;
    if caps & 0x8000_0000 == 0 {
        return None; // not a system battery (for example a UPS or a mouse)
    }
    let wait = [tag, 0, 0, 0, 0].map(u32::to_le_bytes).concat();
    let s = ioctl(&h, QUERY_STATUS, &wait, 16).unwrap_or_default();
    let chem = String::from_utf8_lossy(i.get(8..12)?).trim_matches(['\0', ' ']).to_string();
    Some(Battery {
        chemistry: Some(match chem.to_ascii_uppercase().as_str() {
            "LION" | "LI-I" | "LII" => "Lithium-ion".into(),
            "LIP" | "LIPO" => "Lithium-polymer".into(),
            "NIMH" => "Nickel-metal hydride".into(),
            _ => chem,
        })
        .filter(|s| !s.is_empty()),
        design_mwh: some(u32_at(&i, 12)),
        full_mwh: some(u32_at(&i, 16)),
        cycles: some(u32_at(&i, 32)),
        now_mwh: some(u32_at(&s, 4)),
        voltage_mv: some(u32_at(&s, 8)),
        rate_mw: u32_at(&s, 12).filter(|&v| v != 0x8000_0000).map(|v| v as i32),
        charging: u32_at(&s, 0).unwrap_or(0) & 4 != 0,
        relative_units: caps & 0x4000_0000 != 0,
    })
}
