//! The USB port map: what is plugged in where, and at what speed it really runs.
use super::{ioctl, open_device, pnp, Access, Handle};
use crate::util::{u16_at, u32_at};
use serde::Serialize;
use windows::core::GUID;

const HUB: GUID = GUID::from_u128(0xf18a0e88_c30c_11d0_8815_00a0c906bed8);
const NODE_INFORMATION: u32 = 0x0022_0408;
const CONNECTION_INFORMATION_EX: u32 = 0x0022_0448;
const CONNECTION_INFORMATION_EX_V2: u32 = 0x0022_045C;
const CONNECTION_DRIVERKEY: u32 = 0x0022_0420;

#[derive(Clone, Debug, Serialize)]
pub struct Port {
    pub hub: String,
    pub port: u32,
    pub driver_key: Option<String>,
    pub vendor_id: u16,
    pub product_id: u16,
    pub speed: &'static str,
    pub usb_version: String,
    pub is_hub: bool,
    /// The device can do USB 3 but is running at USB 2 speed.
    pub slower_than_device: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Map {
    pub hubs: u32,
    pub ports: u32,
    pub used: Vec<Port>,
}

pub fn map() -> Map {
    let mut m = Map::default();
    for path in pnp::interfaces(&HUB) {
        let Some(h) = open_device(&path, Access::Query).or_else(|| open_device(&path, Access::ReadWrite)) else { continue };
        let Some(info) = ioctl(&h, NODE_INFORMATION, &[0; 76], 76) else { continue };
        let ports = info.get(6).copied().unwrap_or(0) as u32;
        m.hubs += 1;
        m.ports += ports;
        let hub = path.trim_start_matches(r"\\?\").split('#').take(3).collect::<Vec<_>>().join("\\");
        m.used.extend((1..=ports).filter_map(|p| one(&h, &hub, p)));
    }
    m
}

fn one(h: &Handle, hub: &str, port: u32) -> Option<Port> {
    let mut q = vec![0u8; 35 + 30 * 11]; // header plus room for the pipe list
    q[..4].copy_from_slice(&port.to_le_bytes());
    let n = q.len();
    let i = ioctl(h, CONNECTION_INFORMATION_EX, &q, n)?;
    if u32_at(&i, 31)? != 1 {
        return None; // DeviceConnected
    }
    let v2 = ioctl(h, CONNECTION_INFORMATION_EX_V2, &[port, 16, 7, 0].map(u32::to_le_bytes).concat(), 16);
    let flags = v2.and_then(|v| u32_at(&v, 12)).unwrap_or(0);
    let mut k = vec![0u8; 1024];
    k[..4].copy_from_slice(&port.to_le_bytes());
    let key = ioctl(h, CONNECTION_DRIVERKEY, &k, 1024).map(|b| {
        crate::util::utf16z(&b[8..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
    });
    let bcd = u16_at(&i, 6)?;
    Some(Port {
        hub: hub.to_string(),
        port,
        driver_key: key.filter(|k| !k.is_empty()),
        vendor_id: u16_at(&i, 12)?,
        product_id: u16_at(&i, 14)?,
        speed: match (i[23], flags) {
            (_, f) if f & 4 != 0 => "10 Gbps or faster (SuperSpeed+)",
            (3.., _) => "5 Gbps (SuperSpeed)",
            (_, f) if f & 1 != 0 => "5 Gbps (SuperSpeed)",
            (2, _) => "480 Mbps (High Speed)",
            (1, _) => "12 Mbps (Full Speed)",
            _ => "1.5 Mbps (Low Speed)",
        },
        usb_version: format!("{:x}.{:x}", bcd >> 8, bcd >> 4 & 15),
        is_hub: i[24] != 0,
        slower_than_device: flags & 2 != 0 && flags & 1 == 0,
    })
}

/// Company behind a USB vendor id, for the brands people actually own.
pub fn vendor(id: u16) -> Option<&'static str> {
    Some(match id {
        0x03F0 => "HP",
        0x0409 => "NEC",
        0x041E => "Creative",
        0x045E => "Microsoft",
        0x046D => "Logitech",
        0x04A9 => "Canon",
        0x04B8 => "Epson",
        0x04E8 => "Samsung",
        0x04F2 => "Chicony",
        0x0501 | 0x0502 => "Acer",
        0x054C => "Sony",
        0x056A => "Wacom",
        0x057E => "Nintendo",
        0x05AC => "Apple",
        0x05E3 => "Genesys Logic",
        0x0665 => "Cypress",
        0x0781 => "SanDisk",
        0x0930 => "Toshiba",
        0x0951 => "Kingston / HyperX",
        0x0955 => "NVIDIA",
        0x0A12 => "Cambridge Silicon Radio",
        0x0B05 => "ASUS",
        0x0BC2 => "Seagate",
        0x0BDA => "Realtek",
        0x0C45 => "Microdia",
        0x0D8C => "C-Media",
        0x0DB0 => "MSI",
        0x0E8D => "MediaTek",
        0x0F0D => "Hori",
        0x1038 => "SteelSeries",
        0x1058 => "Western Digital",
        0x1235 => "Focusrite",
        0x125F => "ADATA",
        0x12D1 => "Huawei",
        0x1395 => "Sennheiser / EPOS",
        0x13D3 => "IMC Networks",
        0x145F => "Trust",
        0x1462 => "MSI",
        0x1532 => "Razer",
        0x174C => "ASMedia",
        0x17EF => "Lenovo",
        0x18D1 => "Google",
        0x1A2C => "China Resource Semico",
        0x1B1C => "Corsair",
        0x1B3F => "Generalplus",
        0x1E7D => "Roccat",
        0x1EA7 => "SHARKOON",
        0x2109 => "VIA Labs",
        0x2188 => "CalDigit",
        0x22D4 => "Laview",
        0x2341 => "Arduino",
        0x239A => "Adafruit",
        0x24AE => "Rapoo",
        0x258A => "Sinowealth",
        0x2717 => "Xiaomi",
        0x276D => "YSTEK",
        0x2833 => "Meta",
        0x28DE => "Valve",
        0x2886 => "Seeed",
        0x28BD => "XP-Pen",
        0x2DC8 => "8BitDo",
        0x30DE => "Kioxia",
        0x320F => "Evision",
        0x3151 => "Yichip",
        0x31E3 => "Wooting",
        0x3297 => "ZSA",
        0x342D | 0x3434 => "Keychron",
        0x3554 => "Compx",
        0x36B0 => "MonsGeek",
        0x373B => "ATK",
        0x8087 => "Intel",
        0xFEED => "QMK keyboard",
        _ => return None,
    })
}
