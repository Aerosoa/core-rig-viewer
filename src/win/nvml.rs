//! NVIDIA readings from NVML, the library nvidia-smi itself is built on.
//! Everything is optional: an unsupported reading is None, never zero.
use super::Lib;
use serde::Serialize;
use std::ffi::c_void;
use std::sync::OnceLock;

type Dev = *mut c_void;
type U1 = unsafe extern "system" fn(Dev, *mut u32) -> i32;
type U2 = unsafe extern "system" fn(Dev, u32, *mut u32) -> i32;
type Text = unsafe extern "system" fn(Dev, *mut u8, u32) -> i32;
type Blob = unsafe extern "system" fn(Dev, *mut u8) -> i32;

pub struct Nvml {
    lib: Lib,
    devs: Vec<usize>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct LiveGpu {
    pub index: usize,
    pub name: String,
    pub util: Option<u32>,
    pub mem_util: Option<u32>,
    pub vram_total: Option<u64>,
    pub vram_used: Option<u64>,
    pub temp: Option<u32>,
    pub clock: Option<u32>,
    pub mem_clock: Option<u32>,
    pub fan: Option<u32>,
    pub fan_rpm: Option<u32>,
    pub power: Option<f64>,
    pub gen: Option<u32>,
    pub width: Option<u32>,
    pub limits: Vec<&'static str>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StaticGpu {
    pub index: usize,
    pub name: String,
    pub device_id: u32,
    pub subsystem_id: u32,
    pub bus: u32,
    pub vram_total: Option<u64>,
    pub vram_reserved: Option<u64>,
    pub bar1_total: Option<u64>,
    pub vbios: Option<String>,
    pub architecture: Option<&'static str>,
    pub cores: Option<u32>,
    pub bus_width: Option<u32>,
    pub max_clock: Option<u32>,
    pub max_mem_clock: Option<u32>,
    pub power_limit_w: Option<f64>,
    pub power_default_w: Option<f64>,
    pub power_min_w: Option<f64>,
    pub power_max_w: Option<f64>,
    pub temp_max: Option<u32>,
    pub temp_slowdown: Option<u32>,
    pub temp_shutdown: Option<u32>,
    pub fans: Option<u32>,
    pub link_gen: Option<u32>,
    pub link_width: Option<u32>,
    pub link_max_gen: Option<u32>,
    pub link_max_width: Option<u32>,
    pub card_max_gen: Option<u32>,
}

pub fn get() -> Option<&'static Nvml> {
    static N: OnceLock<Option<Nvml>> = OnceLock::new();
    N.get_or_init(Nvml::load).as_ref()
}

impl Nvml {
    fn load() -> Option<Nvml> {
        unsafe {
            let lib = Lib::load("nvml.dll")?;
            let init: unsafe extern "system" fn() -> i32 = lib.get("nvmlInit_v2")?;
            if init() != 0 {
                return None;
            }
            let count: unsafe extern "system" fn(*mut u32) -> i32 = lib.get("nvmlDeviceGetCount_v2")?;
            let by_index: unsafe extern "system" fn(u32, *mut Dev) -> i32 = lib.get("nvmlDeviceGetHandleByIndex_v2")?;
            let mut n = 0;
            if count(&mut n) != 0 {
                return None;
            }
            let devs = (0..n)
                .filter_map(|i| {
                    let mut d = std::ptr::null_mut();
                    (by_index(i, &mut d) == 0).then_some(d as usize)
                })
                .collect();
            Some(Nvml { lib, devs })
        }
    }

    fn num(&self, d: Dev, f: &str) -> Option<u32> {
        let mut v = 0;
        unsafe { (self.lib.get::<U1>(f)?(d, &mut v) == 0).then_some(v) }
    }

    fn num2(&self, d: Dev, f: &str, arg: u32) -> Option<u32> {
        let mut v = 0;
        unsafe { (self.lib.get::<U2>(f)?(d, arg, &mut v) == 0).then_some(v) }
    }

    fn text(&self, d: Dev, f: &str) -> Option<String> {
        let mut b = [0u8; 128];
        unsafe {
            (self.lib.get::<Text>(f)?(d, b.as_mut_ptr(), 128) == 0)
                .then(|| String::from_utf8_lossy(&b).trim_end_matches('\0').split('\0').next().unwrap_or("").to_string())
        }
    }

    fn blob<const N: usize>(&self, d: Dev, f: &str, mut b: [u64; N]) -> Option<[u64; N]> {
        unsafe { (self.lib.get::<Blob>(f)?(d, b.as_mut_ptr() as _) == 0).then_some(b) }
    }

    /// (total, reserved, used)
    fn memory(&self, d: Dev) -> Option<(u64, Option<u64>, u64)> {
        let v2 = [40 | 2 << 24, 0, 0, 0, 0u64]; // version, total, reserved, free, used
        if let Some(m) = self.blob(d, "nvmlDeviceGetMemoryInfo_v2", v2) {
            return Some((m[1], Some(m[2]), m[4]));
        }
        self.blob(d, "nvmlDeviceGetMemoryInfo", [0u64; 3]).map(|m| (m[0], None, m[2]))
    }

    pub fn driver_version(&self) -> Option<String> {
        let mut b = [0u8; 96];
        unsafe {
            let f: unsafe extern "system" fn(*mut u8, u32) -> i32 = self.lib.get("nvmlSystemGetDriverVersion")?;
            (f(b.as_mut_ptr(), 96) == 0).then(|| String::from_utf8_lossy(&b).split('\0').next().unwrap_or("").to_string())
        }
    }

    pub fn cuda_version(&self) -> Option<String> {
        let mut v = 0i32;
        unsafe {
            let f: unsafe extern "system" fn(*mut i32) -> i32 = self.lib.get("nvmlSystemGetCudaDriverVersion_v2")?;
            (f(&mut v) == 0 && v > 0).then(|| format!("{}.{}", v / 1000, v % 1000 / 10))
        }
    }

    pub fn statics(&self) -> Vec<StaticGpu> {
        self.devs.iter().enumerate().map(|(index, &d)| self.one_static(index, d as Dev)).collect()
    }

    fn one_static(&self, index: usize, d: Dev) -> StaticGpu {
        let watts = |v: Option<u32>| v.map(|v| v as f64 / 1000.0);
        // nvmlPciInfo_t: char[16], domain, bus, device, pciDeviceId, pciSubSystemId, char[32]
        let mut pci = [0u32; 20];
        let ok = unsafe { self.lib.get::<Blob>("nvmlDeviceGetPciInfo_v3").is_some_and(|f| f(d, pci.as_mut_ptr() as _) == 0) };
        if !ok {
            pci = [0; 20];
        }
        let mem = self.memory(d);
        let (mut lo, mut hi) = (0u32, 0u32);
        let range = unsafe {
            self.lib
                .get::<unsafe extern "system" fn(Dev, *mut u32, *mut u32) -> i32>("nvmlDeviceGetPowerManagementLimitConstraints")
                .is_some_and(|f| f(d, &mut lo, &mut hi) == 0)
        };
        StaticGpu {
            index,
            name: self.text(d, "nvmlDeviceGetName").unwrap_or_default(),
            bus: pci[5],
            device_id: pci[7],
            subsystem_id: pci[8],
            vram_total: mem.map(|m| m.0),
            vram_reserved: mem.and_then(|m| m.1),
            bar1_total: self.blob(d, "nvmlDeviceGetBAR1MemoryInfo", [0u64; 3]).map(|b| b[0]).filter(|&b| b > 0),
            vbios: self.text(d, "nvmlDeviceGetVbiosVersion"),
            architecture: self.num(d, "nvmlDeviceGetArchitecture").and_then(|a| {
                Some(match a {
                    2 => "Kepler",
                    3 => "Maxwell",
                    4 => "Pascal",
                    5 => "Volta",
                    6 => "Turing",
                    7 => "Ampere",
                    8 => "Ada Lovelace",
                    9 => "Hopper",
                    10 => "Blackwell",
                    _ => return None,
                })
            }),
            cores: self.num(d, "nvmlDeviceGetNumGpuCores"),
            bus_width: self.num(d, "nvmlDeviceGetMemoryBusWidth"),
            max_clock: self.num2(d, "nvmlDeviceGetMaxClockInfo", 0),
            max_mem_clock: self.num2(d, "nvmlDeviceGetMaxClockInfo", 2),
            power_limit_w: watts(self.num(d, "nvmlDeviceGetEnforcedPowerLimit")),
            power_default_w: watts(self.num(d, "nvmlDeviceGetPowerManagementDefaultLimit")),
            power_min_w: watts(range.then_some(lo)),
            power_max_w: watts(range.then_some(hi)),
            temp_shutdown: self.num2(d, "nvmlDeviceGetTemperatureThreshold", 0),
            temp_slowdown: self.num2(d, "nvmlDeviceGetTemperatureThreshold", 1),
            temp_max: self.num2(d, "nvmlDeviceGetTemperatureThreshold", 3),
            fans: self.num(d, "nvmlDeviceGetNumFans"),
            link_gen: self.num(d, "nvmlDeviceGetCurrPcieLinkGeneration"),
            link_width: self.num(d, "nvmlDeviceGetCurrPcieLinkWidth"),
            link_max_gen: self.num(d, "nvmlDeviceGetMaxPcieLinkGeneration"),
            link_max_width: self.num(d, "nvmlDeviceGetMaxPcieLinkWidth"),
            card_max_gen: self.num(d, "nvmlDeviceGetGpuMaxPcieLinkGeneration"),
        }
    }

    pub fn live(&self) -> Vec<LiveGpu> {
        self.devs.iter().enumerate().map(|(index, &d)| self.one_live(index, d as Dev)).collect()
    }

    fn one_live(&self, index: usize, d: Dev) -> LiveGpu {
        let util = self.blob(d, "nvmlDeviceGetUtilizationRates", [0u64; 1]).map(|u| (u[0] as u32, (u[0] >> 32) as u32));
        let mem = self.memory(d);
        let mut rpm = [12 | 1 << 24, 0u32, 0]; // version, fan index, speed
        let rpm_ok =
            unsafe { self.lib.get::<Blob>("nvmlDeviceGetFanSpeedRPM").is_some_and(|f| f(d, rpm.as_mut_ptr() as _) == 0) };
        let reasons = self.blob(d, "nvmlDeviceGetCurrentClocksThrottleReasons", [0u64; 1]).map(|r| r[0]).unwrap_or(0);
        LiveGpu {
            index,
            name: self.text(d, "nvmlDeviceGetName").unwrap_or_default(),
            util: util.map(|u| u.0),
            mem_util: util.map(|u| u.1),
            vram_total: mem.map(|m| m.0),
            vram_used: mem.map(|m| m.2),
            temp: self.num2(d, "nvmlDeviceGetTemperature", 0),
            clock: self.num2(d, "nvmlDeviceGetClockInfo", 0),
            mem_clock: self.num2(d, "nvmlDeviceGetClockInfo", 2),
            fan: self.num(d, "nvmlDeviceGetFanSpeed"),
            fan_rpm: rpm_ok.then_some(rpm[2]),
            power: self.num(d, "nvmlDeviceGetPowerUsage").map(|p| (p as f64 / 100.0).round() / 10.0),
            gen: self.num(d, "nvmlDeviceGetCurrPcieLinkGeneration"),
            width: self.num(d, "nvmlDeviceGetCurrPcieLinkWidth"),
            limits: [
                (0x04, "Power limit"),
                (0x08, "Hardware slowdown"),
                (0x20, "Temperature (software)"),
                (0x40, "Temperature (hardware)"),
                (0x80, "Power brake"),
            ]
            .iter()
            .filter(|(b, _)| reasons & b != 0)
            .map(|(_, n)| *n)
            .collect(),
        }
    }
}
