//! Graphics adapters from DXGI and the WDDM kernel, plus an isolated API probe.
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{GetDC, HDC};
use windows::Win32::Graphics::OpenGL::*;
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WS_POPUP};

#[derive(Clone, Debug, Serialize)]
pub struct Adapter {
    pub name: String,
    pub luid: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub subsystem_id: u32,
    pub revision: u32,
    pub dedicated_video_memory: u64,
    pub dedicated_system_memory: u64,
    pub shared_system_memory: u64,
    pub software: bool,
    #[serde(skip)]
    pub raw_luid: LUID,
}

/// "00000000_0000c4ea", the same digits performance counters use.
pub fn luid_key(l: LUID) -> String {
    format!("{:08x}_{:08x}", l.HighPart as u32, l.LowPart)
}

pub fn adapters() -> Vec<Adapter> {
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return vec![] };
        let mut out: Vec<Adapter> = vec![];
        for i in 0.. {
            let Ok(a) = f.EnumAdapters1(i) else { break };
            let Ok(d) = a.GetDesc1() else { continue };
            let luid = luid_key(d.AdapterLuid);
            if out.iter().any(|o| o.luid == luid) {
                continue;
            }
            out.push(Adapter {
                name: crate::util::utf16z(&d.Description).trim().to_string(),
                luid,
                vendor_id: d.VendorId,
                device_id: d.DeviceId,
                subsystem_id: d.SubSysId,
                revision: d.Revision,
                dedicated_video_memory: d.DedicatedVideoMemory as u64,
                dedicated_system_memory: d.DedicatedSystemMemory as u64,
                shared_system_memory: d.SharedSystemMemory as u64,
                software: d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || d.VendorId == 0x1414,
                raw_luid: d.AdapterLuid,
            });
        }
        out
    }
}

// ---- WDDM kernel queries (the source Task Manager uses) ----
#[repr(C)]
struct OpenLuid {
    luid: LUID,
    handle: u32,
}
#[repr(C)]
struct Query {
    handle: u32,
    kind: i32,
    data: *mut c_void,
    size: u32,
}
#[link(name = "gdi32")]
extern "system" {
    fn D3DKMTOpenAdapterFromLuid(p: *mut OpenLuid) -> i32;
    fn D3DKMTQueryAdapterInfo(p: *const Query) -> i32;
    fn D3DKMTCloseAdapter(p: *const u32) -> i32;
}

pub struct Kernel(u32);
impl Drop for Kernel {
    fn drop(&mut self) {
        unsafe {
            D3DKMTCloseAdapter(&self.0);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
#[repr(C)]
pub struct PerfData {
    pub physical_adapter: u32,
    pub memory_hz: u64,
    pub max_memory_hz: u64,
    pub max_memory_hz_oc: u64,
    pub memory_bandwidth: u64,
    pub pcie_bandwidth: u64,
    pub fan_rpm: u32,
    /// Tenths of a percent of the board's power limit.
    pub power_permille: u32,
    /// Tenths of a degree Celsius.
    pub temperature_dc: u32,
    pub power_state_override: u8,
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
#[repr(C)]
pub struct PerfCaps {
    pub physical_adapter: u32,
    pub max_memory_bandwidth: u64,
    pub max_pcie_bandwidth: u64,
    pub max_fan_rpm: u32,
    pub temperature_max: u32,
    pub temperature_warning: u32,
}

impl Kernel {
    pub fn open(luid: LUID) -> Option<Kernel> {
        let mut o = OpenLuid { luid, handle: 0 };
        unsafe { (D3DKMTOpenAdapterFromLuid(&mut o) == 0).then_some(Kernel(o.handle)) }
    }
    fn query<T: Default>(&self, kind: i32) -> Option<T> {
        let mut v = T::default();
        let q = Query { handle: self.0, kind, data: &mut v as *mut T as _, size: std::mem::size_of::<T>() as u32 };
        unsafe { (D3DKMTQueryAdapterInfo(&q) == 0).then_some(v) }
    }
    /// (supported, enabled) for hardware-accelerated GPU scheduling.
    pub fn hags(&self) -> Option<(bool, bool)> {
        self.query::<u32>(70).map(|v| (v & 1 != 0, v & 2 != 0))
    }
    /// 3200 means WDDM 3.2.
    pub fn wddm(&self) -> Option<String> {
        self.query::<u32>(13).filter(|&v| v >= 1000).map(|v| format!("WDDM {}.{}", v / 1000, v % 1000 / 100))
    }
    pub fn perf(&self) -> Option<PerfData> {
        self.query(62)
    }
    pub fn caps(&self) -> Option<PerfCaps> {
        self.query(63)
    }
}

// ---- API probe, run in a short-lived child process ----
// Creating graphics devices loads the whole vendor driver. Doing it in a child
// keeps CORE small and means a driver crash cannot take the app down.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Probe {
    pub d3d12: Vec<D3d12>,
    pub vulkan: Vec<Vulkan>,
    pub opengl: Option<OpenGl>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct D3d12 {
    pub luid: String,
    pub feature_level: String,
    pub shader_model: Option<String>,
    pub raytracing: Option<String>,
    pub mesh_shaders: bool,
    pub variable_rate_shading: Option<String>,
    pub sampler_feedback: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Vulkan {
    pub name: String,
    pub api: String,
    pub vendor_id: u32,
    pub device_id: u32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct OpenGl {
    pub version: String,
    pub renderer: String,
    pub vendor: String,
    pub glsl: Option<String>,
}

pub fn run_probe() -> Probe {
    std::env::set_var("VK_LOADER_LAYERS_DISABLE", "~implicit~"); // overlays are not part of the hardware
    Probe { d3d12: unsafe { d3d12() }, vulkan: unsafe { vulkan() }.unwrap_or_default(), opengl: unsafe { opengl() } }
}

unsafe fn d3d12() -> Vec<D3d12> {
    let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return vec![] };
    let mut out: Vec<D3d12> = vec![];
    for i in 0.. {
        let Ok(a) = f.EnumAdapters1(i) else { break };
        let Ok(desc) = a.GetDesc1() else { continue };
        let luid = luid_key(desc.AdapterLuid);
        if desc.VendorId == 0x1414 || out.iter().any(|o| o.luid == luid) {
            continue;
        }
        let levels = [
            (D3D_FEATURE_LEVEL_12_2, "12_2"),
            (D3D_FEATURE_LEVEL_12_1, "12_1"),
            (D3D_FEATURE_LEVEL_12_0, "12_0"),
            (D3D_FEATURE_LEVEL_11_1, "11_1"),
            (D3D_FEATURE_LEVEL_11_0, "11_0"),
        ];
        let made = levels.iter().find_map(|(l, n)| {
            let mut d: Option<ID3D12Device> = None;
            D3D12CreateDevice(&a, *l, &mut d).ok()?;
            Some((d?, *n))
        });
        let Some((dev, level)) = made else { continue };
        let mut o5 = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
        let mut o6 = D3D12_FEATURE_DATA_D3D12_OPTIONS6::default();
        let mut o7 = D3D12_FEATURE_DATA_D3D12_OPTIONS7::default();
        let ok5 = feature(&dev, D3D12_FEATURE_D3D12_OPTIONS5, &mut o5);
        let ok6 = feature(&dev, D3D12_FEATURE_D3D12_OPTIONS6, &mut o6);
        let ok7 = feature(&dev, D3D12_FEATURE_D3D12_OPTIONS7, &mut o7);
        // An older runtime rejects models it does not know, so step down until one is accepted.
        let sm = (0x60..=0x6A).rev().find_map(|m| {
            let mut s = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL(m) };
            feature(&dev, D3D12_FEATURE_SHADER_MODEL, &mut s).then_some(s.HighestShaderModel.0)
        });
        out.push(D3d12 {
            luid,
            feature_level: level.into(),
            shader_model: sm.map(|m| format!("{}.{}", m >> 4, m & 15)),
            raytracing: (ok5 && o5.RaytracingTier.0 > 0)
                .then(|| format!("{}.{}", o5.RaytracingTier.0 / 10, o5.RaytracingTier.0 % 10)),
            mesh_shaders: ok7 && o7.MeshShaderTier.0 > 0,
            sampler_feedback: ok7 && o7.SamplerFeedbackTier.0 > 0,
            variable_rate_shading: (ok6 && o6.VariableShadingRateTier.0 > 0)
                .then(|| o6.VariableShadingRateTier.0.to_string()),
        });
    }
    out
}

unsafe fn feature<T>(d: &ID3D12Device, f: D3D12_FEATURE, v: &mut T) -> bool {
    d.CheckFeatureSupport(f, v as *mut T as _, std::mem::size_of::<T>() as u32).is_ok()
}

unsafe fn vulkan() -> Option<Vec<Vulkan>> {
    #[repr(C)]
    struct CreateInfo {
        s_type: u32,
        next: *const c_void,
        flags: u32,
        app: *const c_void,
        layers: u32,
        layer_names: *const c_void,
        exts: u32,
        ext_names: *const c_void,
    }
    type Create = unsafe extern "system" fn(*const CreateInfo, *const c_void, *mut *mut c_void) -> i32;
    type Enum = unsafe extern "system" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
    type Props = unsafe extern "system" fn(*mut c_void, *mut u8);
    let lib = super::Lib::load("vulkan-1.dll")?;
    let (create, list, props) = (
        lib.get::<Create>("vkCreateInstance")?,
        lib.get::<Enum>("vkEnumeratePhysicalDevices")?,
        lib.get::<Props>("vkGetPhysicalDeviceProperties")?,
    );
    let null = std::ptr::null();
    let info =
        CreateInfo { s_type: 1, next: null, flags: 0, app: null, layers: 0, layer_names: null, exts: 0, ext_names: null };
    let mut inst = std::ptr::null_mut();
    if create(&info, null, &mut inst) != 0 {
        return None;
    }
    let mut n = 0;
    list(inst, &mut n, std::ptr::null_mut());
    let mut devs = vec![std::ptr::null_mut(); n as usize];
    list(inst, &mut n, devs.as_mut_ptr());
    Some(
        devs.iter()
            .take(n as usize)
            .map(|&d| {
                let mut b = vec![0u64; 512]; // VkPhysicalDeviceProperties is 824 bytes
                props(d, b.as_mut_ptr() as _);
                let b = std::slice::from_raw_parts(b.as_ptr() as *const u8, 4096);
                let u = |o| crate::util::u32_at(b, o).unwrap_or(0);
                let v = u(0);
                Vulkan {
                    api: format!("{}.{}.{}", v >> 22 & 127, v >> 12 & 1023, v & 4095),
                    vendor_id: u(8),
                    device_id: u(12),
                    name: String::from_utf8_lossy(&b[20..276]).split('\0').next().unwrap_or("").to_string(),
                }
            })
            .collect(),
    )
}

unsafe fn opengl() -> Option<OpenGl> {
    let class = crate::util::wide("STATIC");
    let w = CreateWindowExW(
        Default::default(),
        PCWSTR(class.as_ptr()),
        PCWSTR::null(),
        WS_POPUP,
        0,
        0,
        16,
        16,
        None,
        None,
        None,
        None,
    )
    .ok()?;
    let dc: HDC = GetDC(Some(w));
    let pfd = PIXELFORMATDESCRIPTOR {
        nSize: std::mem::size_of::<PIXELFORMATDESCRIPTOR>() as u16,
        nVersion: 1,
        dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
        iPixelType: PFD_TYPE_RGBA,
        cColorBits: 32,
        cDepthBits: 24,
        ..Default::default()
    };
    let fmt = ChoosePixelFormat(dc, &pfd);
    SetPixelFormat(dc, fmt, &pfd).ok()?;
    let rc = wglCreateContext(dc).ok()?;
    wglMakeCurrent(dc, rc).ok()?;
    let s = |n: u32| {
        let p = glGetString(n);
        (!p.is_null()).then(|| PCSTR(p).to_string().unwrap_or_default())
    };
    let out = OpenGl { vendor: s(GL_VENDOR)?, renderer: s(GL_RENDERER)?, version: s(GL_VERSION)?, glsl: s(0x8B8C) };
    let _ = wglMakeCurrent(HDC::default(), HGLRC::default());
    let _ = wglDeleteContext(rc);
    Some(out)
}

/// Runs the probe in a child process with a deadline.
pub fn probe() -> Result<Probe, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .arg("--probe-gpu")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut pipe = child.stdout.take().ok_or("no output pipe")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut pipe, &mut s);
        s
    });
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed().as_secs() < 25 => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                return Err("The graphics driver did not answer within 25 seconds.".into());
            }
        }
    }
    let out = reader.join().map_err(|_| "reader failed")?;
    serde_json::from_str(out.trim()).map_err(|_| "The graphics driver closed the probe early.".into())
}

pub fn vendor(id: u32) -> &'static str {
    match id {
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x5143 => "Qualcomm",
        0x1414 => "Microsoft",
        _ => "Unknown vendor",
    }
}

/// Card maker from the PCI subsystem vendor id.
pub fn board_vendor(subsystem: u32) -> Option<&'static str> {
    Some(match subsystem & 0xFFFF {
        0x10DE => "NVIDIA",
        0x1002 => "AMD",
        0x8086 => "Intel",
        0x1043 => "ASUS",
        0x1458 => "Gigabyte",
        0x1462 => "MSI",
        0x3842 => "EVGA",
        0x19DA => "Zotac",
        0x1569 => "Palit",
        0x10B0 => "Gainward",
        0x1B4C => "KFA2 / Galax",
        0x196E => "PNY",
        0x1ACC => "Point of View",
        0x7377 => "Colorful",
        0x1DA2 => "Sapphire",
        0x174B => "Sapphire / PC Partner",
        0x148C => "PowerColor",
        0x1682 => "XFX",
        0x1849 => "ASRock",
        0x1EAE => "XFX",
        0x1028 => "Dell",
        0x103C => "HP",
        0x17AA => "Lenovo",
        0x1025 => "Acer",
        _ => return None,
    })
}

/// Some cards advertise 16 lanes but only have 8 (or 4) wired to the connector.
/// Matching on the product name avoids blaming the slot for a design choice.
pub fn wired_lanes(name: &str) -> Option<u32> {
    let n = name.to_ascii_uppercase();
    let has = |s: &str| {
        n.find(s).is_some_and(|i| !n[i + s.len()..].starts_with(|c: char| c.is_ascii_digit()))
    };
    const X8: [&str; 14] = [
        "RTX 5060", "RTX 5050", "RTX 4060", "RTX 4050", "RTX 3050", "RX 7600", "RX 7700S", "RX 6650", "RX 6600",
        "RX 5500", "ARC A380", "ARC A310", "ARC B580", "ARC B570",
    ];
    const X4: [&str; 3] = ["RX 6500", "RX 6400", "RX 6300"];
    if X4.iter().any(|s| has(s)) {
        Some(4)
    } else if X8.iter().any(|s| has(s)) {
        Some(8)
    } else {
        None
    }
}

/// 32.0.16.1088 -> 610.88 (NVIDIA hides its own number in the last five digits).
pub fn nvidia_version(full: &str) -> Option<String> {
    let d: String = full.split('.').skip(2).collect();
    let t = d.get(d.len().checked_sub(5)?..)?;
    t.bytes().all(|b| b.is_ascii_digit()).then(|| format!("{}.{}", t[..3].trim_start_matches('0'), &t[3..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_numbers() {
        assert_eq!(nvidia_version("32.0.16.1088").as_deref(), Some("610.88"));
        assert_eq!(nvidia_version("31.0.15.4617").as_deref(), Some("546.17"));
        assert_eq!(nvidia_version("bad"), None);
    }

    #[test]
    fn lane_table_matches_whole_model_numbers() {
        assert_eq!(wired_lanes("NVIDIA GeForce RTX 5060"), Some(8));
        assert_eq!(wired_lanes("NVIDIA GeForce RTX 4060 Ti"), Some(8));
        assert_eq!(wired_lanes("NVIDIA GeForce RTX 4070"), None);
        assert_eq!(wired_lanes("AMD Radeon RX 6500 XT"), Some(4));
        assert_eq!(wired_lanes("AMD Radeon RX 6800"), None);
    }

    #[test]
    fn perf_struct_matches_the_kernel_layout() {
        assert_eq!(std::mem::size_of::<PerfData>(), 64);
        assert_eq!(std::mem::size_of::<PerfCaps>(), 40);
        assert_eq!(std::mem::size_of::<Query>(), 24);
    }

    #[test]
    fn finds_a_real_adapter() {
        assert!(!adapters().is_empty());
    }
}
