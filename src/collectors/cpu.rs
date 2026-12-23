use super::Shared;
use crate::facts::Cpu;
use crate::model::{Output, Raw, Row, Section, Status};
use crate::util::{bytes, ghz};
use crate::win::cpu::{self, Cache};
use crate::win::reg::{self, Root};
use crate::win::{pdh, smbios, wmi};
use serde_json::json;
use windows::Win32::System::Threading::{IsProcessorFeaturePresent, PROCESSOR_FEATURE_ID};

const KEY: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
/// Every useful property except LoadPercentage, which makes Windows sample for a full second.
const WQL: &str = "SELECT Name, Caption, Description, Manufacturer, SocketDesignation, NumberOfCores, NumberOfEnabledCore, \
NumberOfLogicalProcessors, ThreadCount, MaxClockSpeed, ExtClock, L2CacheSize, L3CacheSize, AddressWidth, DataWidth, Architecture, \
Family, Level, Revision, Stepping, ProcessorType, UpgradeMethod, Availability, CpuStatus, Status, Role, \
VirtualizationFirmwareEnabled, VMMonitorModeExtensions, SecondLevelAddressTranslationExtensions FROM Win32_Processor";
pub const NO_CORE_TEMP: &str = "Core temperatures live in protected processor registers that only a signed kernel driver can read, and Windows \
ships none. CORE does not install drivers. To see them, run HWiNFO or Core Temp next to CORE.";

pub fn collect(_: &Shared) -> Output<Cpu> {
    let mut raw = Raw::default();
    let id = cpu::cpuid();
    let topo = cpu::topology();
    raw.put("CPUID instruction", &id);
    raw.put("GetLogicalProcessorInformationEx", &topo);
    raw.put("SMBIOS type 4 (Processor)", smbios::table().raw(4));
    raw.put("SMBIOS type 7 (Cache)", smbios::table().raw(7));
    if let Some(k) = reg::Key::open(Root::Machine, KEY) {
        raw.put(format!(r"Registry HKLM\{KEY}"), k.json());
    }
    let w = wmi::fetch(&mut raw, r"root\cimv2", WQL).unwrap_or_default();
    let w = w.first();
    let bios = smbios::table().first(4);

    let classes: std::collections::BTreeSet<u8> = topo.cores.iter().map(|c| c.efficiency_class).collect();
    let hybrid = classes.len() > 1;
    let top = classes.iter().max().copied();
    let count = |p: bool| topo.cores.iter().filter(|c| (Some(c.efficiency_class) == top) == p).count() as u32;
    let sum = |level: u8| topo.caches.iter().filter(|c| c.level == level).map(|c| c.size as u64).sum::<u64>();

    let feature = |n: u32| unsafe { IsProcessorFeaturePresent(PROCESSOR_FEATURE_ID(n)).as_bool() };
    let hypervisor = id.hypervisor.is_some();
    // With Hyper-V or VBS running, Windows itself uses VT-x, which proves it is on
    // even though the per-CPU flag then reads false.
    let virtualization = if hypervisor || feature(21) { Some(true) } else { w.and_then(|w| w.b("VirtualizationFirmwareEnabled")) };
    let energy = pdh::once(r"\Energy Meter(*)\Power");
    raw.put("Performance counter Energy Meter (mW)", energy.iter().map(|(n, v)| json!({ "meter": n, "milliwatts": v })).collect::<Vec<_>>());
    let has_power = energy.iter().any(|(n, v)| n.to_ascii_lowercase().ends_with("_pkg") && *v > 0.0);

    let base = id
        .base_mhz
        .or_else(|| reg::dword(Root::Machine, KEY, "~MHz"))
        .or_else(|| w.and_then(|w| w.u("MaxClockSpeed")).map(|v| v as u32));
    let boost = id.max_mhz.or_else(|| bios.and_then(|b| b.u16(0x14)).map(|v| v as u32).filter(|&v| Some(v) > base && v < 8000));
    let vendor = match id.vendor.as_str() {
        "GenuineIntel" => "Intel",
        "AuthenticAMD" => "AMD",
        v => v,
    };
    let microcode = reg::get(Root::Machine, KEY, "Update Revision").and_then(|v| match v {
        reg::Val::Bin(b) => crate::util::u32_at(&b, 4).filter(|&v| v != 0).or_else(|| crate::util::u32_at(&b, 0)),
        v => v.u32(),
    });
    let f = Cpu {
        name: tidy(&id.brand),
        vendor: vendor.into(),
        codename: cpu::codename(&id.vendor, id.family, id.model).map(str::to_string),
        socket: bios.and_then(|b| b.text(4)).or_else(|| w.and_then(|w| w.s("SocketDesignation"))),
        cores: topo.cores.len() as u32,
        threads: topo.cores.iter().map(|c| c.threads).sum(),
        p_cores: hybrid.then(|| count(true)),
        e_cores: hybrid.then(|| count(false)),
        base_mhz: base,
        boost_mhz: boost,
        l1: sum(1),
        l2: sum(2),
        l3: sum(3),
        family: id.family,
        model: id.model,
        stepping: id.stepping,
        microcode,
        virtualization,
        hypervisor,
        package_power: has_power,
    };

    let virt_name = if vendor == "AMD" { "AMD-V" } else { "Intel VT-x" };
    let sections = vec![
        Section::new(
            "Processor",
            vec![
                Row::new("Model", &f.name),
                Row::new("Maker", vendor),
                Row::new("Generation", &f.codename).hint("Identified from the CPUID family and model numbers."),
                Row::new("Socket", &f.socket),
                Row::new("Architecture", "64-bit (x86-64)"),
                Row::new("Cores", f.cores),
                Row::new("Threads", f.threads),
                Row::new(
                    "Core types",
                    match (f.p_cores, f.e_cores) {
                        (Some(p), Some(e)) => format!("{p} performance + {e} efficiency"),
                        _ => format!("{} identical cores", f.cores),
                    },
                ),
                Row::new("Family, model, stepping", format!("{}, {}, {}", id.family, id.model, id.stepping)).mono(),
                Row::new("Microcode", microcode.map(|m| format!("0x{m:X}"))).mono(),
            ],
        ),
        Section::new(
            "Clocks and power",
            vec![
                Row::new("Base clock", base.map(ghz)),
                Row::new("Maximum boost clock", boost.map(ghz)),
                Row::new("Current clock", None::<String>).live("cpu_mhz").missing("Measured live. Waiting for the first sample."),
                Row::new("Package power", None::<String>).live("cpu_w").missing(if has_power {
                    "Measured live. Waiting for the first sample."
                } else {
                    "This processor's energy meter is not exposed by Windows."
                }),
                Row::new("Bus clock", id.bus_mhz.or_else(|| bios.and_then(|b| b.u16(0x12)).map(|v| v as u32).filter(|&v| v > 0)).map(|v| format!("{v} MHz"))),
                Row::na(
                    "Power limits (PL1 / PL2)",
                    "Stored in protected processor registers. Reading them needs a kernel driver, which CORE does not install. Your BIOS shows them under CPU power management.",
                ),
                Row::na("Core temperature", NO_CORE_TEMP),
            ],
        ),
        Section::new(
            "Cache",
            vec![
                Row::new("L1", cache(&topo.caches, 1, f.l1)),
                Row::new("L2", cache(&topo.caches, 2, f.l2)),
                Row::new("L3", cache(&topo.caches, 3, f.l3)),
            ],
        ),
        Section::new(
            "Virtualization",
            vec![
                Row::flag(virt_name, virtualization, "On", "Off in BIOS", true),
                Row::new("Second-level address translation", if hypervisor || feature(20) { "Supported" } else { "Not reported" }),
                Row::new("Hypervisor running", id.hypervisor.as_deref().map(|h| if h == "Microsoft Hv" { "Yes (Microsoft Hyper-V)" } else { h }).unwrap_or("No"))
                    .status(if hypervisor { Status::Ok } else { Status::Off })
                    .note("Windows starts one for memory integrity, WSL 2, or Hyper-V."),
            ],
        ),
        Section::new("Instruction sets", vec![Row::new("Supported", id.features.join(", "))]),
    ];
    Output { sections, facts: f, raw }
}

/// "12th Gen Intel(R) Core(TM) i5-12400F" -> "Intel Core i5-12400F"
pub fn tidy(brand: &str) -> String {
    let mut s = brand.replace("(R)", "").replace("(TM)", "").replace("(tm)", "");
    for cut in [" CPU", " Processor"] {
        s = s.replace(cut, "");
    }
    if let Some(i) = s.find(" @ ") {
        s.truncate(i);
    }
    if let Some(i) = s.find("Gen ") {
        if s[..i].trim_end().ends_with("th") {
            s = s[i + 4..].to_string();
        }
    }
    for tail in ["-Core", " with Radeon Graphics"] {
        if let Some(i) = s.find(tail) {
            // "AMD Ryzen 7 7800X3D 8-Core" -> drop the trailing "8-Core"
            let head = s[..i].trim_end_matches(|c: char| c.is_ascii_digit()).trim_end().to_string();
            s = head;
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "7.5 MB (6 × 1.25 MB)"
fn cache(all: &[Cache], level: u8, total: u64) -> Option<String> {
    let mut parts: Vec<String> = vec![];
    for kind in ["Data", "Instruction", "Unified"] {
        let mut sizes = std::collections::BTreeMap::<u32, u32>::new();
        for c in all.iter().filter(|c| c.level == level && c.kind == kind) {
            *sizes.entry(c.size).or_default() += 1;
        }
        for (size, n) in sizes.into_iter().rev() {
            let label = if kind == "Unified" { String::new() } else { format!(" {}", kind.to_lowercase()) };
            parts.push(if n > 1 { format!("{n} × {}{label}", bytes(size as u64)) } else { format!("{}{label}", bytes(size as u64)) });
        }
    }
    match parts.len() {
        0 => None,
        1 if !parts[0].contains('×') => Some(bytes(total)),
        _ => Some(format!("{} ({})", bytes(total), parts.join(", "))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(tidy("12th Gen Intel(R) Core(TM) i5-12400F"), "Intel Core i5-12400F");
        assert_eq!(tidy("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"), "Intel Core i7-9700K");
        assert_eq!(tidy("AMD Ryzen 7 7800X3D 8-Core Processor"), "AMD Ryzen 7 7800X3D");
        assert_eq!(tidy("AMD Ryzen 7 5800H with Radeon Graphics"), "AMD Ryzen 7 5800H");
        assert_eq!(tidy("Intel(R) Core(TM) Ultra 7 265K"), "Intel Core Ultra 7 265K");
    }
}
