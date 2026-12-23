//! Wi-Fi link details. Loaded on demand: some Windows editions have no WLAN service.
use super::Lib;
use crate::util::utf16z;
use serde::Serialize;
use std::ffi::c_void;
use windows::core::GUID;
use windows::Win32::NetworkManagement::WiFi::*;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Link {
    pub guid: String,
    pub description: String,
    pub connected: bool,
    pub ssid: Option<String>,
    pub protocol: Option<&'static str>,
    pub signal_pct: Option<u32>,
    pub rssi_dbm: Option<i32>,
    pub channel: Option<u32>,
    pub band: Option<&'static str>,
    pub rx_mbps: Option<f64>,
    pub tx_mbps: Option<f64>,
    pub security: Option<&'static str>,
    /// Windows 11 hides Wi-Fi details from desktop apps while location access is off.
    pub blocked: bool,
}

type Open = unsafe extern "system" fn(u32, *const c_void, *mut u32, *mut *mut c_void) -> u32;
type Close = unsafe extern "system" fn(*mut c_void, *const c_void) -> u32;
type Enum = unsafe extern "system" fn(*mut c_void, *const c_void, *mut *mut WLAN_INTERFACE_INFO_LIST) -> u32;
type Query = unsafe extern "system" fn(*mut c_void, *const GUID, i32, *const c_void, *mut u32, *mut *mut c_void, *mut i32) -> u32;
type Bss = unsafe extern "system" fn(
    *mut c_void,
    *const GUID,
    *const DOT11_SSID,
    i32,
    i32,
    *const c_void,
    *mut *mut WLAN_BSS_LIST,
) -> u32;
type Free = unsafe extern "system" fn(*mut c_void);

pub fn links() -> Vec<Link> {
    unsafe { read().unwrap_or_default() }
}

unsafe fn read() -> Option<Vec<Link>> {
    let lib = Lib::load("wlanapi.dll")?;
    let open: Open = lib.get("WlanOpenHandle")?;
    let close: Close = lib.get("WlanCloseHandle")?;
    let list: Enum = lib.get("WlanEnumInterfaces")?;
    let query: Query = lib.get("WlanQueryInterface")?;
    let bss: Bss = lib.get("WlanGetNetworkBssList")?;
    let free: Free = lib.get("WlanFreeMemory")?;
    let null = std::ptr::null();
    let (mut ver, mut h) = (0, std::ptr::null_mut());
    if open(2, null, &mut ver, &mut h) != 0 {
        return None;
    }
    let mut p = std::ptr::null_mut();
    let mut out = vec![];
    if list(h, null, &mut p) == 0 && !p.is_null() {
        let items = std::slice::from_raw_parts((*p).InterfaceInfo.as_ptr(), (*p).dwNumberOfItems as usize);
        for i in items {
            let get = |op: i32| -> Result<(*mut c_void, u32), u32> {
                let (mut n, mut d) = (0u32, std::ptr::null_mut());
                match query(h, &i.InterfaceGuid, op, null, &mut n, &mut d, std::ptr::null_mut()) {
                    0 if !d.is_null() => Ok((d, n)),
                    e => Err(e),
                }
            };
            let mut l = Link {
                guid: format!("{{{:?}}}", i.InterfaceGuid),
                description: utf16z(&i.strInterfaceDescription),
                connected: i.isState == wlan_interface_state_connected,
                ..Default::default()
            };
            match get(7) {
                Ok((d, _)) => {
                    let c = &*(d as *const WLAN_CONNECTION_ATTRIBUTES);
                    let a = &c.wlanAssociationAttributes;
                    let ssid = &a.dot11Ssid;
                    l.ssid = Some(String::from_utf8_lossy(&ssid.ucSSID[..(ssid.uSSIDLength as usize).min(32)]).to_string());
                    l.signal_pct = Some(a.wlanSignalQuality);
                    l.rx_mbps = Some(a.ulRxRate as f64 / 1000.0);
                    l.tx_mbps = Some(a.ulTxRate as f64 / 1000.0);
                    l.protocol = protocol(a.dot11PhyType.0);
                    l.security = Some(match c.wlanSecurityAttributes.dot11AuthAlgorithm.0 {
                        1 => "Open",
                        2 => "WEP",
                        3 | 4 => "WPA",
                        6 | 7 => "WPA2",
                        8 | 9 | 11 => "WPA3",
                        10 => "Enhanced Open (OWE)",
                        _ => "Other",
                    });
                    let mut b = std::ptr::null_mut();
                    if bss(h, &i.InterfaceGuid, ssid, 1, 0, null, &mut b) == 0 && !b.is_null() {
                        let e = std::slice::from_raw_parts((*b).wlanBssEntries.as_ptr(), (*b).dwNumberOfItems as usize);
                        if let Some(e) = e.iter().find(|e| e.dot11Bssid == a.dot11Bssid) {
                            l.band = band(e.ulChCenterFrequency / 1000);
                        }
                        free(b as _);
                    }
                    free(d);
                }
                Err(5) => l.blocked = true,
                Err(_) => {}
            }
            if let Ok((d, n)) = get(8) {
                if n >= 4 {
                    l.channel = Some(*(d as *const u32));
                }
                free(d);
            }
            if let Ok((d, n)) = get(0x1000_0102) {
                if n >= 4 {
                    l.rssi_dbm = Some(*(d as *const i32));
                }
                free(d);
            }
            out.push(l);
        }
        free(p as _);
    }
    close(h, null);
    Some(out)
}

fn protocol(phy: i32) -> Option<&'static str> {
    Some(match phy {
        4 => "802.11a",
        5 => "802.11b",
        6 => "802.11g",
        7 => "Wi-Fi 4 (802.11n)",
        8 => "Wi-Fi 5 (802.11ac)",
        10 => "Wi-Fi 6 (802.11ax)",
        11 => "Wi-Fi 7 (802.11be)",
        _ => return None,
    })
}

fn band(mhz: u32) -> Option<&'static str> {
    match mhz {
        2400..=2500 => Some("2.4 GHz"),
        4900..=5924 => Some("5 GHz"),
        5925..=7125 => Some("6 GHz"),
        _ => None,
    }
}
