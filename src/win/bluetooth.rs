//! Bluetooth radio and paired devices. Never starts a scan or inquiry.
use super::{ioctl, Handle};
use crate::util::utf16z;
use serde::Serialize;
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Foundation::HANDLE;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Radio {
    pub name: String,
    pub address: String,
    pub version: Option<String>,
    pub maker: Option<&'static str>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Paired {
    pub name: String,
    pub address: String,
    pub kind: &'static str,
    pub connected: bool,
}

fn address(a: u64) -> String {
    a.to_be_bytes()[2..].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

pub fn radio() -> Option<Radio> {
    unsafe {
        let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: std::mem::size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut h = HANDLE::default();
        let find = BluetoothFindFirstRadio(&p, &mut h).ok()?;
        let _ = BluetoothFindRadioClose(find);
        let h = Handle(h);
        let mut i = BLUETOOTH_RADIO_INFO { dwSize: std::mem::size_of::<BLUETOOTH_RADIO_INFO>() as u32, ..Default::default() };
        if BluetoothGetRadioInfo(h.0, &mut i) != 0 {
            return None;
        }
        // IOCTL_BTH_GET_LOCAL_INFO -> BTH_LOCAL_RADIO_INFO, whose last field is the LMP version
        let lmp = ioctl(&h, 0x0041_0000, &[], 512).and_then(|b| b.get(lmp_offset(b.len())?).copied());
        Some(Radio {
            name: utf16z(&i.szName),
            address: address(i.address.Anonymous.ullLong),
            version: lmp.and_then(lmp_version).map(str::to_string),
            maker: maker(i.manufacturer),
        })
    }
}

/// The reply is 292 bytes on 64-bit Windows and 284 when fully packed. Either way the
/// version is the last byte.
fn lmp_offset(len: usize) -> Option<usize> {
    matches!(len, 284 | 292).then(|| len - 1)
}

fn lmp_version(v: u8) -> Option<&'static str> {
    Some(match v {
        4 => "2.1",
        5 => "3.0",
        6 => "4.0",
        7 => "4.1",
        8 => "4.2",
        9 => "5.0",
        10 => "5.1",
        11 => "5.2",
        12 => "5.3",
        13 => "5.4",
        14 => "6.0",
        15 => "6.1",
        _ => return None,
    })
}

fn maker(id: u16) -> Option<&'static str> {
    Some(match id {
        2 => "Intel",
        10 => "Qualcomm (CSR)",
        13 => "Texas Instruments",
        15 => "Broadcom",
        29 => "Qualcomm",
        70 => "MediaTek",
        72 => "Marvell",
        76 => "Apple",
        93 => "Realtek",
        305 => "Cypress",
        _ => return None,
    })
}

pub fn paired() -> Vec<Paired> {
    unsafe {
        let s = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnAuthenticated: true.into(),
            fReturnRemembered: true.into(),
            fReturnConnected: true.into(),
            fReturnUnknown: false.into(),
            fIssueInquiry: false.into(),
            ..Default::default()
        };
        let mut d = BLUETOOTH_DEVICE_INFO { dwSize: std::mem::size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
        let Ok(f) = BluetoothFindFirstDevice(&s, &mut d) else { return vec![] };
        let mut out = vec![];
        loop {
            out.push(Paired {
                name: utf16z(&d.szName),
                address: address(d.Address.Anonymous.ullLong),
                kind: class(d.ulClassofDevice),
                connected: d.fConnected.as_bool(),
            });
            if BluetoothFindNextDevice(f, &mut d).is_err() {
                break;
            }
        }
        let _ = BluetoothFindDeviceClose(f);
        out
    }
}

fn class(c: u32) -> &'static str {
    match (c >> 8 & 31, c >> 2 & 63) {
        (1, _) => "Computer",
        (2, _) => "Phone",
        (4, 1 | 2) => "Headset",
        (4, 6) => "Headphones",
        (4, 5 | 7 | 10) => "Speaker",
        (4, _) => "Audio device",
        (5, m) if m >> 4 == 1 => "Keyboard",
        (5, m) if m >> 4 == 2 => "Mouse",
        (5, m) if m & 15 == 2 => "Game controller",
        (5, _) => "Input device",
        (7, _) => "Wearable",
        _ => "Device",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(address(0x0000_1122_3344_5566), "11:22:33:44:55:66");
        assert_eq!(class(0x240404), "Headset");
        assert_eq!(class(0x002508), "Game controller");
    }
}
