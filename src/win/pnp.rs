//! Every present Plug and Play device with its properties, via CfgMgr32.
use crate::util::{filetime_to_unix, utf16z, wide, Date};
use serde::Serialize;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::DEVPROPKEY;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub class: String,
    pub manufacturer: Option<String>,
    /// Product string reported by the device itself over the bus.
    pub reported_name: Option<String>,
    pub container: Option<String>,
    pub parent: Option<String>,
    pub location: Option<String>,
    pub service: Option<String>,
    pub driver_key: Option<String>,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
    pub driver_provider: Option<String>,
    pub driver_inf: Option<String>,
    pub hardware_id: Option<String>,
    pub problem: Option<u32>,
    #[serde(skip)]
    pub inst: u32,
}

impl Device {
    pub fn driver_day(&self) -> Option<Date> {
        Date::parse(self.driver_date.as_deref()?)
    }
    /// "22 Jul 2026 (5 months ago)". Windows stamps its own drivers with a fixed 2006 date
    /// so that any vendor driver ranks higher, which would read as absurdly old.
    pub fn driver_date_text(&self) -> Option<String> {
        if self.inbox() { Some("Built into Windows".into()) } else { self.driver_day().map(|d| d.with_age()) }
    }
    pub fn inbox(&self) -> bool {
        self.driver_date.as_deref() == Some("2006-06-21")
    }
    /// Whose driver package the device belongs to, for devices Windows cannot name.
    pub fn chip_maker(&self) -> Option<&'static str> {
        let id = self.id.to_ascii_uppercase();
        [(r"PCI\VEN_8086", "Intel"), (r"ACPI\INT", "Intel"), (r"PCI\VEN_1022", "AMD"), (r"ACPI\AMD", "AMD"), (r"PCI\VEN_10DE", "NVIDIA"),
            (r"PCI\VEN_10EC", "Realtek"), (r"PCI\VEN_1002", "AMD")]
            .iter()
            .find(|(p, _)| id.starts_with(p))
            .map(|p| p.1)
    }
    /// The most specific name available.
    pub fn best_name(&self) -> &str {
        self.reported_name.as_deref().filter(|s| s.len() > 2).unwrap_or(&self.name)
    }
    /// "VID_046D&PID_C08B" -> (046D, C08B)
    pub fn vid_pid(&self) -> Option<(String, String)> {
        let up = self.id.to_ascii_uppercase();
        let grab = |tag: &str| up.find(tag).and_then(|i| up.get(i + 4..i + 8)).map(str::to_string);
        Some((grab("VID_")?, grab("PID_")?))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Prop {
    Str(String),
    List(Vec<String>),
    Num(u64),
    Bool(bool),
    Guid(GUID),
    Time(i64),
}

impl Prop {
    pub fn str(self) -> Option<String> {
        match self {
            Prop::Str(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
            Prop::List(l) => l.into_iter().next(),
            _ => None,
        }
    }
    pub fn num(self) -> Option<u64> {
        match self {
            Prop::Num(n) => Some(n),
            Prop::Bool(b) => Some(b as u64),
            _ => None,
        }
    }
}

pub fn prop(inst: u32, key: &DEVPROPKEY) -> Option<Prop> {
    unsafe {
        let (mut t, mut len) = (DEVPROPTYPE(0), 0u32);
        if CM_Get_DevNode_PropertyW(inst, key, &mut t, None, &mut len, 0) != CR_BUFFER_SMALL {
            return None;
        }
        let mut b = vec![0u8; len as usize];
        if CM_Get_DevNode_PropertyW(inst, key, &mut t, Some(b.as_mut_ptr()), &mut len, 0) != CR_SUCCESS {
            return None;
        }
        let w = || b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>();
        Some(match (t.0, b.len()) {
            (0x12 | 0x19, _) => Prop::Str(utf16z(&w())),
            (0x2012, _) => {
                Prop::List(w().split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect())
            }
            (0x11, 1..) => Prop::Bool(b[0] != 0),
            (0x02 | 0x03, 1..) => Prop::Num(b[0] as u64),
            (0x04 | 0x05, 2..) => Prop::Num(u16::from_le_bytes([b[0], b[1]]) as u64),
            (0x06 | 0x07, 4..) => Prop::Num(u32::from_le_bytes(b[..4].try_into().ok()?) as u64),
            (0x08 | 0x09, 8..) => Prop::Num(u64::from_le_bytes(b[..8].try_into().ok()?)),
            (0x10, 8..) => Prop::Time(filetime_to_unix(u64::from_le_bytes(b[..8].try_into().ok()?))),
            (0x0D, 16..) => Prop::Guid(GUID::from_values(
                u32::from_le_bytes(b[..4].try_into().ok()?),
                u16::from_le_bytes([b[4], b[5]]),
                u16::from_le_bytes([b[6], b[7]]),
                b[8..16].try_into().ok()?,
            )),
            _ => return None,
        })
    }
}

const PCI: GUID = GUID::from_u128(0x3ab22e31_8264_4b4e_9af5_a8d2d8e33e62);
pub const PCI_CUR_SPEED: DEVPROPKEY = DEVPROPKEY { fmtid: PCI, pid: 9 };
pub const PCI_CUR_WIDTH: DEVPROPKEY = DEVPROPKEY { fmtid: PCI, pid: 10 };
pub const PCI_MAX_SPEED: DEVPROPKEY = DEVPROPKEY { fmtid: PCI, pid: 11 };
pub const PCI_MAX_WIDTH: DEVPROPKEY = DEVPROPKEY { fmtid: PCI, pid: 12 };

pub fn guid_string(g: &GUID) -> String {
    format!("{{{g:?}}}").to_ascii_lowercase()
}

pub fn id_of(inst: u32) -> Option<String> {
    let mut b = [0u16; 512];
    unsafe { (CM_Get_Device_IDW(inst, &mut b, 0) == CR_SUCCESS).then(|| utf16z(&b)) }
}

pub fn locate(id: &str) -> Option<u32> {
    let mut inst = 0;
    unsafe {
        (CM_Locate_DevNodeW(&mut inst, PCWSTR(wide(id).as_ptr()), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS).then_some(inst)
    }
}

pub fn parent(inst: u32) -> Option<u32> {
    let mut p = 0;
    unsafe { (CM_Get_Parent(&mut p, inst, 0) == CR_SUCCESS).then_some(p) }
}

/// Whether a PCIe device hangs off the chipset instead of the processor (Intel desktop
/// and laptop chipsets put their root ports at device 26 to 29 of bus 0).
pub fn on_intel_chipset(inst: u32) -> bool {
    let Some(up) = parent(inst) else { return false };
    id_of(up).is_some_and(|i| i.to_ascii_uppercase().starts_with(r"PCI\VEN_8086"))
        && prop(up, &DEVPKEY_Device_Address).and_then(Prop::num).is_some_and(|a| (26..=29).contains(&(a >> 16)))
}

fn read(id: &str) -> Option<Device> {
    let inst = locate(id)?;
    let s = |k: &DEVPROPKEY| prop(inst, k).and_then(Prop::str);
    let desc = s(&DEVPKEY_Device_DeviceDesc);
    let (mut status, mut problem) = (CM_DEVNODE_STATUS_FLAGS(0), CM_PROB(0));
    let has_problem = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, inst, 0) == CR_SUCCESS }
        && status.0 & DN_HAS_PROBLEM.0 != 0;
    Some(Device {
        name: s(&DEVPKEY_Device_FriendlyName).or(desc).unwrap_or_else(|| "Unnamed device".into()),
        class: s(&DEVPKEY_Device_Class).unwrap_or_default(),
        manufacturer: s(&DEVPKEY_Device_Manufacturer),
        reported_name: s(&DEVPKEY_Device_BusReportedDeviceDesc),
        container: match prop(inst, &DEVPKEY_Device_ContainerId) {
            Some(Prop::Guid(g)) => Some(guid_string(&g)),
            _ => None,
        },
        parent: parent(inst).and_then(id_of),
        location: s(&DEVPKEY_Device_LocationInfo),
        service: s(&DEVPKEY_Device_Service),
        driver_key: s(&DEVPKEY_Device_Driver),
        driver_version: s(&DEVPKEY_Device_DriverVersion),
        driver_date: match prop(inst, &DEVPKEY_Device_DriverDate) {
            Some(Prop::Time(t)) => Some(Date::from_unix(t).iso()),
            _ => None,
        },
        driver_provider: s(&DEVPKEY_Device_DriverProvider),
        driver_inf: s(&DEVPKEY_Device_DriverInfPath),
        hardware_id: s(&DEVPKEY_Device_HardwareIds),
        problem: has_problem.then_some(problem.0),
        id: id.to_string(),
        inst,
    })
}

/// All devices currently present.
pub fn devices() -> Vec<Device> {
    unsafe {
        let mut n = 0u32;
        if CM_Get_Device_ID_List_SizeW(&mut n, PCWSTR::null(), CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        let mut b = vec![0u16; n as usize + 256];
        if CM_Get_Device_ID_ListW(PCWSTR::null(), &mut b, CM_GETIDLIST_FILTER_PRESENT) != CR_SUCCESS {
            return vec![];
        }
        b.split(|&c| c == 0).filter(|s| !s.is_empty()).filter_map(|s| read(&String::from_utf16_lossy(s))).collect()
    }
}

/// Device interface paths of one class, usable with `open_device`.
pub fn interfaces(class: &GUID) -> Vec<String> {
    unsafe {
        let mut n = 0u32;
        let f = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        if CM_Get_Device_Interface_List_SizeW(&mut n, class, PCWSTR::null(), f) != CR_SUCCESS || n < 2 {
            return vec![];
        }
        let mut b = vec![0u16; n as usize];
        if CM_Get_Device_Interface_ListW(class, PCWSTR::null(), &mut b, f) != CR_SUCCESS {
            return vec![];
        }
        b.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// Negotiated and supported PCIe link of a device, plus what its slot offers.
pub fn pcie_link(inst: u32) -> Option<crate::facts::PcieLink> {
    let n = |i: u32, k: &DEVPROPKEY| prop(i, k).and_then(Prop::num).map(|v| v as u32).filter(|&v| v > 0 && v <= 32);
    let gen = n(inst, &PCI_CUR_SPEED);
    let width = n(inst, &PCI_CUR_WIDTH);
    if gen.is_none() && width.is_none() {
        return None;
    }
    let up = parent(inst);
    Some(crate::facts::PcieLink {
        gen,
        width,
        max_gen: n(inst, &PCI_MAX_SPEED),
        max_width: n(inst, &PCI_MAX_WIDTH),
        slot_gen: up.and_then(|p| n(p, &PCI_MAX_SPEED)),
        slot_width: up.and_then(|p| n(p, &PCI_MAX_WIDTH)),
        wired_width: None,
    })
}

/// Size of the largest memory window the device was given (its main BAR).
pub fn largest_memory_window(inst: u32) -> Option<u64> {
    unsafe {
        let mut conf = 0usize;
        if CM_Get_First_Log_Conf(Some(&mut conf), inst, ALLOC_LOG_CONF) != CR_SUCCESS {
            return None;
        }
        let mut best = None;
        for (kind, large) in [(ResType_Mem, false), (ResType_MemLarge, true)] {
            let (mut des, mut next) = (conf, 0usize);
            while CM_Get_Next_Res_Des(&mut next, des, kind, None, 0) == CR_SUCCESS {
                let mut size = 0u32;
                if CM_Get_Res_Des_Data_Size(&mut size, next, 0) == CR_SUCCESS && size as usize >= 24 {
                    let mut b = vec![0u8; size as usize];
                    if CM_Get_Res_Des_Data(next, b.as_mut_ptr() as _, size, 0) == CR_SUCCESS {
                        // MEM_DES and MEM_LARGE_DES share this prefix: count, type, base, end
                        let base = crate::util::u64_at(&b, 8).unwrap_or(0);
                        let end = crate::util::u64_at(&b, 16).unwrap_or(0);
                        if end > base {
                            best = best.max(Some(end - base + 1));
                        }
                    }
                }
                let _ = large;
                if des != conf {
                    let _ = CM_Free_Res_Des_Handle(des);
                }
                des = next;
            }
            if des != conf {
                let _ = CM_Free_Res_Des_Handle(des);
            }
        }
        let _ = CM_Free_Log_Conf_Handle(conf);
        best
    }
}

/// Plain-English meaning of Device Manager problem codes.
pub fn problem_text(code: u32) -> &'static str {
    match code {
        1 => "Not configured correctly",
        3 => "Driver may be corrupted, or memory is low",
        9 => "Firmware reports invalid resources",
        10 => "Device cannot start",
        12 => "Not enough free resources",
        14 => "Needs a restart to work",
        18 => "Driver needs reinstalling",
        19 => "Registry configuration is damaged",
        21 => "Windows is removing this device",
        22 => "Disabled by the user",
        24 => "Not present or not working properly",
        28 => "Driver is not installed",
        29 => "Disabled by firmware",
        31 => "Windows cannot load the required driver",
        32 => "Its driver service is disabled",
        37 => "Driver failed to initialize",
        38 => "An older copy of the driver is still in memory",
        39 => "Driver is corrupted or missing",
        43 => "Stopped because it reported problems",
        45 => "Not connected",
        48 => "Driver blocked for compatibility reasons",
        52 => "Driver signature cannot be verified",
        _ => "Reports a problem",
    }
}
