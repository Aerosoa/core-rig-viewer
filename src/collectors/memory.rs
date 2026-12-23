use super::Shared;
use crate::facts::{Memory, Slot};
use crate::model::{Output, Raw, Row, Section, Sens, Status};
use crate::util::bytes;
use crate::win::smbios::{self, Rec};
use serde_json::json;
use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows::Win32::System::SystemInformation::{GetPhysicallyInstalledSystemMemory, GlobalMemoryStatusEx, MEMORYSTATUSEX};

pub fn status() -> MEMORYSTATUSEX {
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    m
}

pub fn collect(shared: &Shared) -> Output<Memory> {
    let mut raw = Raw::default();
    let chipset = super::board::chipset_of(shared);
    let locked = chipset.as_deref().and_then(super::board::memory_oc) == Some(false);
    let t = smbios::table();
    raw.put("SMBIOS type 16 (Memory array)", t.raw(16));
    raw.put("SMBIOS type 17 (Memory device)", t.raw(17));
    let m = status();
    let perf = perf();
    raw.put("GlobalMemoryStatusEx", json!({
        "total_physical": m.ullTotalPhys, "available_physical": m.ullAvailPhys, "load_percent": m.dwMemoryLoad,
        "commit_limit": m.ullTotalPageFile, "commit_available": m.ullAvailPageFile,
    }));

    let slots: Vec<(Slot, &Rec)> = t.of(17).filter(|r| r.u8(0x0E) != Some(0x0B)).map(|r| (slot(r), r)).collect();
    let filled: Vec<&Slot> = slots.iter().map(|s| &s.0).filter(|s| s.filled).collect();
    let mut kb = 0u64;
    let installed = unsafe { GetPhysicallyInstalledSystemMemory(&mut kb).is_ok() }
        .then_some(kb * 1024)
        .filter(|&b| b > 0)
        .unwrap_or_else(|| filled.iter().filter_map(|s| s.capacity).sum());
    let array = t.first(16);
    let max_capacity = array.and_then(|a| match a.u32(7)? {
        0x8000_0000 => a.u64(0x0F),
        kb => Some(kb as u64 * 1024),
    });
    let rated = filled.iter().filter_map(|s| s.rated).min();
    let f = Memory {
        installed,
        usable: m.ullTotalPhys,
        ddr: filled.first().and_then(|s| s.kind.clone()),
        speed: filled.iter().filter_map(|s| s.speed).min(),
        rated,
        rated_source: rated.map(|_| "Read from the module part number".into()),
        channels: channels(&filled),
        slots_used: filled.len() as u32,
        slots: slots.iter().map(|s| s.0.clone()).collect(),
        max_capacity,
        used_percent: m.dwMemoryLoad,
    };

    let mts = |v: Option<u32>| v.map(|v| format!("{v} MT/s"));
    let below = matches!((f.speed, f.rated), (Some(s), Some(r)) if s + 50 < r);
    let mut sections = vec![
        Section::new(
            "Memory",
            vec![
                Row::new("Installed", bytes(installed)),
                Row::new("Usable by Windows", bytes(f.usable)).note("The rest is reserved by firmware and hardware."),
                Row::new("Type", &f.ddr),
                match (below, locked) {
                    (true, true) => Row::new("Running speed", mts(f.speed)).status(Status::Ok).hint(format!(
                        "The fastest this board allows. The {} chipset has no memory overclocking, so a faster kit runs at the processor's official speed.",
                        chipset.as_deref().unwrap_or("installed")
                    )),
                    _ => Row::new("Running speed", mts(f.speed)).status(if below { Status::Warn } else { Status::Ok }),
                },
                Row::new("Rated speed of the kit", mts(f.rated))
                    .hint("Decoded from the part number printed on the modules. It is the speed their XMP or EXPO profile is sold for.")
                    .missing("The part number does not contain a speed CORE can decode with confidence."),
                Row::new("Channels", f.channels.map(channel_name)).missing("The firmware's slot names do not say which channel each slot belongs to."),
                Row::new("Slots used", format!("{} of {}", f.slots_used, f.slots.len())),
                Row::new("Maximum supported", max_capacity.map(bytes)).note("As declared by the BIOS."),
                Row::new("Error correction", array.and_then(|a| a.u8(6)).and_then(|e| Some(match e {
                    3 => "None",
                    4 => "Parity",
                    5 => "Single-bit ECC",
                    6 => "Multi-bit ECC",
                    7 => "CRC",
                    _ => return None,
                }))),
                Row::na("Timings (CL, tRCD, tRP)", "Timings are stored on the modules and in the memory controller. Reading them needs a kernel driver, which CORE does not install. CPU-Z shows them on its Memory tab."),
            ],
        ),
        Section::new(
            "In use now",
            vec![
                Row::new("In use", format!("{} ({}%)", bytes(m.ullTotalPhys - m.ullAvailPhys), m.dwMemoryLoad)).live("mem_used"),
                Row::new("Available", bytes(m.ullAvailPhys)).live("mem_avail"),
                Row::new("Committed", format!("{} of {}", bytes(m.ullTotalPageFile - m.ullAvailPageFile), bytes(m.ullTotalPageFile)))
                    .live("mem_commit")
                    .note("Everything programs have reserved, compared with RAM plus page file."),
                Row::new("Cached files", perf.map(|p| bytes(p.0))).note("Handed back instantly when a program needs it."),
                Row::new("Kernel paged pool", perf.map(|p| bytes(p.1))),
                Row::new("Kernel non-paged pool", perf.map(|p| bytes(p.2))),
            ],
        ),
    ];
    for (s, r) in &slots {
        sections.push(module(s, r));
    }
    Output { sections, facts: f, raw }
}

fn channel_name(n: u32) -> String {
    match n {
        1 => "Single channel".into(),
        2 => "Dual channel".into(),
        3 => "Triple channel".into(),
        4 => "Quad channel".into(),
        n => format!("{n} channels"),
    }
}

/// (system cache, paged pool, non-paged pool) in bytes
fn perf() -> Option<(u64, u64, u64)> {
    let mut p = PERFORMANCE_INFORMATION::default();
    let n = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
    unsafe { GetPerformanceInfo(&mut p, n).ok()? };
    let pg = p.PageSize as u64;
    Some((p.SystemCache as u64 * pg, p.KernelPaged as u64 * pg, p.KernelNonpaged as u64 * pg))
}

fn slot(r: &Rec) -> Slot {
    let capacity = match r.u16(0x0C) {
        Some(0) | None => None,
        Some(0xFFFF) => None,
        Some(0x7FFF) => r.u32(0x1C).map(|mb| (mb as u64 & 0x7FFF_FFFF) << 20),
        Some(v) if v & 0x8000 != 0 => Some((v as u64 & 0x7FFF) << 10),
        Some(v) => Some((v as u64) << 20),
    };
    // 0xFFFF means "see the extended field" on DDR5-era firmware
    let speed = |short: usize, long: usize| match r.u16(short) {
        Some(0xFFFF) => r.u32(long).filter(|&v| v > 0),
        v => v.map(|v| v as u32).filter(|&v| v > 0),
    };
    let part = r.text(0x1A);
    let label = r.text(0x10).unwrap_or_else(|| "Slot".into());
    let bank = r.text(0x11);
    let filled = capacity.is_some();
    Slot {
        channel: channel_key(&label, bank.as_deref()),
        label,
        filled,
        capacity,
        maker: r.text(0x17).map(|m| maker(&m)),
        rated: part.as_deref().and_then(rated_speed),
        part,
        kind: r.u8(0x12).and_then(ddr).map(str::to_string),
        form: r.u8(0x0E).and_then(form).map(str::to_string),
        speed: speed(0x20, 0x58),
        jedec: speed(0x15, 0x54),
    }
}

fn module(s: &Slot, r: &Rec) -> Section {
    if !s.filled {
        return Section::new(&s.label, vec![Row::new("Status", "Empty slot").status(Status::Off)]).sub("Empty");
    }
    let mts = |v: Option<u32>| v.map(|v| format!("{v} MT/s"));
    let volts = |o: usize| r.u16(o).filter(|&v| v > 0).map(|v| format!("{:.2} V", v as f64 / 1000.0));
    Section::new(
        &s.label,
        vec![
            Row::new("Capacity", s.capacity.map(bytes)),
            Row::new("Maker", &s.maker),
            Row::new("Part number", &s.part).mono(),
            Row::new("Type", &s.kind),
            Row::new("Form factor", &s.form),
            Row::new("Running speed", mts(s.speed)),
            Row::new("Speed reported by the module", mts(s.jedec)),
            Row::new("Speed the kit is sold for", mts(s.rated)).missing("The part number does not contain a speed CORE can decode with confidence."),
            Row::new("Voltage", volts(0x26)),
            Row::new("Ranks", r.u8(0x1B).map(|v| v & 15).filter(|&v| v > 0)),
            Row::new("Data width", r.u16(0x0A).filter(|&w| w < 1024).map(|w| format!("{w}-bit"))),
            Row::new("Serial number", r.text(0x18)).sens(Sens::Serial).mono(),
        ],
    )
    .sub([s.capacity.map(bytes), s.kind.clone(), s.maker.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · "))
}

fn ddr(t: u8) -> Option<&'static str> {
    Some(match t {
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x20 => "HBM",
        0x21 => "HBM2",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        0x13 => "DDR2",
        0x12 => "DDR",
        _ => return None,
    })
}

fn form(t: u8) -> Option<&'static str> {
    Some(match t {
        0x09 => "DIMM",
        0x0D => "SO-DIMM",
        0x0C => "RIMM",
        0x0F => "FB-DIMM",
        0x10 => "Soldered",
        0x05 | 0x06 => "Soldered chip",
        _ => return None,
    })
}

/// Firmware sometimes stores the JEDEC code instead of a name.
fn maker(m: &str) -> String {
    let code = m.trim_start_matches("0x").to_ascii_uppercase();
    match code.get(..4).unwrap_or(&code) {
        "80CE" | "CE00" => "Samsung",
        "80AD" | "AD00" => "SK hynix",
        "802C" | "2C00" => "Micron",
        "859B" => "Crucial",
        "0198" | "9801" => "Kingston",
        "04CD" => "G.Skill",
        "029E" | "9E02" => "Corsair",
        "04CB" => "ADATA",
        "04EF" => "Team Group",
        "0551" => "Patriot",
        _ => {
            return match m.to_ascii_lowercase().as_str() {
                s if s.contains("a-data") || s.contains("adata") => "ADATA".into(),
                s if s.contains("g skill") || s.contains("g.skill") => "G.Skill".into(),
                _ => m.to_string(),
            }
        }
    }
    .to_string()
}

/// Which channel a slot belongs to, as a comparable key.
fn channel_key(label: &str, bank: Option<&str>) -> Option<String> {
    let l = label.to_ascii_uppercase();
    let letter_after = |s: &str, tag: &str| {
        s.find(tag).and_then(|i| s[i + tag.len()..].trim_start_matches([' ', '_', '-']).chars().next()).filter(|c| c.is_ascii_alphanumeric())
    };
    let ctrl = letter_after(&l, "CONTROLLER");
    let chan = letter_after(&l, "CHANNEL");
    match (ctrl, chan) {
        // Intel 12th gen and later: two controllers, each with its own channel letters
        (Some(c), Some(h)) => return Some(format!("{c}{h}")),
        (None, Some(h)) => return Some(h.to_string()),
        _ => {}
    }
    // "DIMM_A1", "DDR4_B2", "A1"
    for tok in l.split(['_', ' ', '-']) {
        let b = tok.as_bytes();
        if b.len() == 2 && (b'A'..=b'H').contains(&b[0]) && b[1].is_ascii_digit() {
            return Some((b[0] as char).to_string());
        }
    }
    let b = bank?.to_ascii_uppercase();
    letter_after(&b, "CHANNEL").map(|c| c.to_string())
}

fn channels(filled: &[&Slot]) -> Option<u32> {
    if filled.is_empty() || filled.iter().any(|s| s.channel.is_none()) {
        return None;
    }
    let ddr5 = filled.iter().any(|s| s.kind.as_deref().is_some_and(|k| k.contains("DDR5")));
    let keys: std::collections::BTreeSet<String> = filled
        .iter()
        .filter_map(|s| {
            let k = s.channel.clone()?;
            // A DDR5 module fills two 32-bit subchannels of one controller, so count controllers
            Some(if ddr5 && k.len() == 2 { k[..1].to_string() } else { k })
        })
        .collect();
    Some(keys.len() as u32)
}

/// The speed a kit is sold for, decoded from its part number.
pub fn rated_speed(part: &str) -> Option<u32> {
    const KNOWN: [u32; 40] = [
        1333, 1600, 1866, 2133, 2400, 2666, 2800, 2933, 3000, 3200, 3333, 3400, 3466, 3600, 3733, 3800, 4000, 4133, 4266,
        4400, 4600, 4800, 5200, 5600, 6000, 6200, 6400, 6600, 6666, 6800, 7000, 7200, 7400, 7600, 7800, 8000, 8200, 8400,
        8800, 9000,
    ];
    let p = part.to_ascii_uppercase();
    let d = p.as_bytes();
    // Kingston writes hundreds only: KF436C17 is DDR4-3600, KVR32N22 is 3200
    for (tag, skip) in [("KF3", 3), ("KF4", 3), ("KF5", 3), ("KVR", 3)] {
        if let Some(n) = p.strip_prefix(&tag[..skip]).and_then(|r| r.get(..2)).and_then(|n| n.parse::<u32>().ok()) {
            let v = n * 100 + if n == 26 { 66 } else if n == 21 || n == 29 || n == 37 { 33 } else { 0 };
            return KNOWN.contains(&v).then_some(v);
        }
    }
    // Crucial Ballistix and Pro: BL8G36C16U4B is 3600, CP16G60C36U5 is 6000
    if p.starts_with("BL") || p.starts_with("CP") {
        if let Some(i) = p.find('G') {
            if let Some(n) = p.get(i + 1..i + 3).and_then(|n| n.parse::<u32>().ok()) {
                if p.as_bytes().get(i + 3) == Some(&b'C') && KNOWN.contains(&(n * 100)) {
                    return Some(n * 100);
                }
            }
        }
    }
    // Everyone else spells the speed out: AX4U36008G18I, F4-3600C18, CMK16GX4M2B3200C16
    (0..d.len().saturating_sub(3)).find_map(|i| {
        let v: u32 = p.get(i..i + 4)?.parse().ok()?;
        (d[i].is_ascii_digit() && KNOWN.contains(&v)).then_some(v)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_numbers() {
        assert_eq!(rated_speed("AX4U36008G18I-BBKD35"), Some(3600));
        assert_eq!(rated_speed("F4-3200C16-8GVKB"), Some(3200));
        assert_eq!(rated_speed("F5-6000J3038F16G"), Some(6000));
        assert_eq!(rated_speed("CMK32GX5M2B5600C36"), Some(5600));
        assert_eq!(rated_speed("KF436C17BB/8"), Some(3600));
        assert_eq!(rated_speed("KF552C40-16"), Some(5200));
        assert_eq!(rated_speed("BL8G36C16U4B.M8FE1"), Some(3600));
        assert_eq!(rated_speed("M378A1K43CB2-CTD"), None);
        assert_eq!(rated_speed(""), None);
    }

    #[test]
    fn channel_names() {
        assert_eq!(channel_key("Controller0-ChannelA-DIMM0", None).as_deref(), Some("0A"));
        assert_eq!(channel_key("DIMM_B2", None).as_deref(), Some("B"));
        assert_eq!(channel_key("DIMM 0", Some("P0 CHANNEL A")).as_deref(), Some("A"));
        assert_eq!(channel_key("DIMM0", None), None);
    }

    #[test]
    fn counts_channels() {
        let s = |c: &str, k: &str| Slot { filled: true, channel: Some(c.into()), kind: Some(k.into()), ..Default::default() };
        let (a, b) = (s("0A", "DDR4"), s("1A", "DDR4"));
        assert_eq!(channels(&[&a, &b]), Some(2));
        assert_eq!(channels(&[&a]), Some(1));
        let (a, b) = (s("0A", "DDR5"), s("0B", "DDR5"));
        assert_eq!(channels(&[&a, &b]), Some(1));
        assert_eq!(channels(&[]), None);
    }
}
