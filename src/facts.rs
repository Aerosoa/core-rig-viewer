//! Typed numbers the diagnostics rules and the interface's visuals work from.
//! `None` always means "could not be read", never zero.
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Facts {
    pub overview: Option<Overview>,
    pub cpu: Option<Cpu>,
    pub gpu: Option<Gpus>,
    pub memory: Option<Memory>,
    pub board: Option<Board>,
    pub storage: Option<Storage>,
    pub displays: Option<Displays>,
    pub network: Option<Network>,
    pub power: Option<Power>,
    pub peripherals: Option<Peripherals>,
    pub system: Option<System>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Overview {
    pub os_name: String,
    pub os_version: Option<String>,
    pub build: u32,
    pub build_full: String,
    pub arch: String,
    pub hostname: String,
    pub maker: Option<String>,
    pub model: Option<String>,
    pub laptop: bool,
    pub form_factor: Option<String>,
    pub uptime_s: u64,
    pub admin: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Cpu {
    pub name: String,
    pub vendor: String,
    pub codename: Option<String>,
    pub socket: Option<String>,
    pub cores: u32,
    pub threads: u32,
    pub p_cores: Option<u32>,
    pub e_cores: Option<u32>,
    pub base_mhz: Option<u32>,
    pub boost_mhz: Option<u32>,
    pub l1: u64,
    pub l2: u64,
    pub l3: u64,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    pub microcode: Option<u32>,
    pub virtualization: Option<bool>,
    pub hypervisor: bool,
    pub package_power: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Gpus {
    pub list: Vec<Gpu>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Gpu {
    pub name: String,
    pub vendor: String,
    pub board_vendor: Option<String>,
    /// "discrete", "integrated" or "virtual"
    pub kind: String,
    pub luid: String,
    pub vram: u64,
    pub driver: Option<String>,
    pub driver_full: Option<String>,
    pub driver_date: Option<String>,
    pub driver_age_days: Option<i64>,
    pub feature_level: Option<String>,
    pub hags_supported: Option<bool>,
    pub hags_enabled: Option<bool>,
    pub rebar: Option<bool>,
    pub bar_bytes: Option<u64>,
    pub link: Option<PcieLink>,
    pub power_limit_w: Option<f64>,
    pub temp_limit_c: Option<i64>,
    pub nvml_index: Option<usize>,
    pub displays: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PcieLink {
    pub gen: Option<u32>,
    pub width: Option<u32>,
    /// What the card itself supports.
    pub max_gen: Option<u32>,
    pub max_width: Option<u32>,
    /// What the slot (root port) supports.
    pub slot_gen: Option<u32>,
    pub slot_width: Option<u32>,
    /// Lanes physically wired on cards that advertise more than they have.
    pub wired_width: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Memory {
    pub installed: u64,
    pub usable: u64,
    pub ddr: Option<String>,
    pub speed: Option<u32>,
    pub rated: Option<u32>,
    pub rated_source: Option<String>,
    pub channels: Option<u32>,
    pub slots: Vec<Slot>,
    pub slots_used: u32,
    pub max_capacity: Option<u64>,
    pub used_percent: u32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Slot {
    pub label: String,
    pub channel: Option<String>,
    pub filled: bool,
    pub capacity: Option<u64>,
    pub maker: Option<String>,
    pub part: Option<String>,
    pub kind: Option<String>,
    pub form: Option<String>,
    pub speed: Option<u32>,
    pub jedec: Option<u32>,
    pub rated: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Board {
    pub vendor: Option<String>,
    pub product: Option<String>,
    pub chipset: Option<String>,
    pub bios_vendor: Option<String>,
    pub bios_version: Option<String>,
    pub bios_date: Option<String>,
    pub bios_age_days: Option<i64>,
    pub uefi: Option<bool>,
    pub secure_boot: Option<bool>,
    pub secure_boot_certs: Option<String>,
    pub tpm: Option<bool>,
    pub tpm_version: Option<String>,
    pub vbs: Option<bool>,
    pub hvci: Option<bool>,
    /// Whether the chipset allows memory above the CPU's official speed.
    pub mem_oc: Option<bool>,
    pub m2_slots_free: Option<u32>,
    pub m2_slots: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Storage {
    pub drives: Vec<Drive>,
    pub volumes: Vec<Volume>,
    pub total: u64,
    pub free: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Drive {
    pub index: u32,
    pub model: String,
    pub bus: String,
    pub media: String,
    pub size: u64,
    pub removable: bool,
    pub boot: bool,
    pub healthy: Option<bool>,
    pub health: Option<String>,
    pub temp_c: Option<i64>,
    pub temp_warn_c: Option<i64>,
    pub wear_used: Option<u32>,
    pub spare: Option<u32>,
    pub hours: Option<u64>,
    pub written: Option<u64>,
    pub media_errors: Option<u64>,
    pub critical_warning: Option<u32>,
    pub trim: Option<bool>,
    pub link: Option<PcieLink>,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Part {
    pub number: u32,
    pub kind: String,
    pub letter: Option<String>,
    pub label: Option<String>,
    pub fs: Option<String>,
    pub size: u64,
    pub free: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Volume {
    pub letter: String,
    pub label: Option<String>,
    pub fs: Option<String>,
    pub size: u64,
    pub free: u64,
    pub system: bool,
    pub removable: bool,
    pub drive: Option<u32>,
    pub encryption: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Displays {
    pub list: Vec<Display>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Display {
    pub name: String,
    pub maker: Option<String>,
    pub gpu: Option<String>,
    pub gpu_luid: String,
    pub connection: String,
    pub primary: bool,
    pub internal: bool,
    pub width: u32,
    pub height: u32,
    pub native_width: Option<u32>,
    pub native_height: Option<u32>,
    pub hz: f64,
    /// Highest refresh rate Windows offers at the current resolution.
    pub max_hz: Option<f64>,
    pub hdr_supported: Option<bool>,
    pub hdr_on: Option<bool>,
    pub bits: Option<u32>,
    pub scale: Option<u32>,
    pub rotation: u32,
    pub inches: Option<f64>,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Network {
    pub adapters: Vec<Adapter>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Adapter {
    pub name: String,
    pub device: String,
    /// "ethernet", "wifi", "bluetooth", "virtual" or "other"
    pub kind: String,
    pub index: u32,
    pub physical: bool,
    pub up: bool,
    pub link_bps: Option<u64>,
    pub max_bps: Option<u64>,
    /// The driver's Speed & Duplex choice, as the driver words it.
    pub speed_setting: Option<String>,
    pub speed_setting_auto: Option<bool>,
    pub default_route: bool,
    pub wifi_signal: Option<u32>,
    pub wifi_band: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Power {
    pub plan: Option<String>,
    pub plan_guid: Option<String>,
    /// "saver", "balanced", "high", "ultimate" or "custom"
    pub plan_kind: String,
    pub mode: Option<String>,
    pub on_ac: Option<bool>,
    pub cpu_min: Option<u32>,
    pub cpu_max: Option<u32>,
    pub battery: Option<Battery>,
    pub sensors: Vec<Sensor>,
    pub fans: Vec<Fan>,
    pub cpu_limit_percent: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Battery {
    pub percent: Option<u32>,
    pub design_mwh: Option<u32>,
    pub full_mwh: Option<u32>,
    pub health: Option<u32>,
    pub cycles: Option<u32>,
    pub chemistry: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Sensor {
    pub name: String,
    pub source: String,
    pub celsius: f64,
    pub warn: Option<f64>,
    pub live: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Fan {
    pub name: String,
    pub rpm: Option<u32>,
    pub percent: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Peripherals {
    pub items: Vec<Peripheral>,
    /// USB 3 devices currently running at USB 2 speed.
    pub slow_usb: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Peripheral {
    /// output, input, keyboard, mouse, camera, controller, bluetooth, usb
    pub kind: String,
    pub name: String,
    pub detail: Option<String>,
    pub active: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct System {
    pub game_mode: Option<bool>,
    pub background_recording: Option<bool>,
    pub fast_startup: Option<bool>,
    /// False when any network profile in use has Windows Firewall off.
    pub firewall: Option<bool>,
    pub firewall_other: Option<String>,
    pub antivirus: Option<bool>,
    pub processes: Vec<Process>,
    pub pagefile_auto: Option<bool>,
    pub pagefile_bytes: Option<u64>,
    pub startup: Vec<Startup>,
    pub reboot_pending: bool,
    pub problem_devices: Vec<Problem>,
    pub drivers: Vec<Driver>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Startup {
    pub name: String,
    pub source: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Problem {
    pub name: String,
    /// "Intel", "AMD", ... when the hardware id gives it away.
    pub maker: Option<String>,
    pub id: String,
    pub code: u32,
    pub meaning: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Driver {
    pub role: String,
    pub device: String,
    pub provider: Option<String>,
    pub version: Option<String>,
    pub date: Option<String>,
    pub age_days: Option<i64>,
}

/// All processes of one program, added together.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Process {
    pub name: String,
    pub exe: String,
    pub count: u32,
    /// Percent of the whole processor.
    pub cpu: f64,
    pub ram: u64,
}
