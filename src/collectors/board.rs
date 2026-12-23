use super::Shared;
use crate::facts::Board;
use crate::model::{Output, Raw, Row, Section, Sens, Status};
use crate::util::{bytes, Date};
use crate::win::reg::{self, Root};
use crate::win::smbios::{self, Rec};
use crate::win::{is_admin, pnp, tpm, wmi};
use serde_json::json;
use windows::Win32::System::SystemInformation::{FirmwareTypeBios, FirmwareTypeUefi, GetFirmwareType, FIRMWARE_TYPE};

const SB: &str = r"SYSTEM\CurrentControlSet\Control\SecureBoot";

pub fn collect(shared: &Shared) -> Output<Board> {
    let mut raw = Raw::default();
    let t = smbios::table();
    for (k, n) in [(0, "BIOS"), (2, "Baseboard"), (8, "Port connectors"), (9, "System slots"), (41, "Onboard devices")] {
        raw.put(format!("SMBIOS type {k} ({n})"), t.raw(k));
    }
    let (bios, base) = (t.first(0), t.first(2));

    let mut kind = FIRMWARE_TYPE::default();
    let uefi = unsafe { GetFirmwareType(&mut kind).is_ok() }
        .then(|| match kind {
            k if k == FirmwareTypeUefi => Some(true),
            k if k == FirmwareTypeBios => Some(false),
            _ => None,
        })
        .flatten();
    let secure_boot = reg::dword(Root::Machine, &format!(r"{SB}\State"), "UEFISecureBootEnabled").map(|v| v == 1);
    let certs = reg::string(Root::Machine, &format!(r"{SB}\Servicing"), "UEFICA2023Status");
    raw.put("Firmware mode and Secure Boot", json!({ "uefi": uefi, "secure_boot": secure_boot, "UEFICA2023Status": certs }));

    let dg = wmi::fetch(&mut raw, r"root\Microsoft\Windows\DeviceGuard", "SELECT * FROM Win32_DeviceGuard").unwrap_or_default();
    let dg = dg.first();
    let running = dg.map(|d| d.nums("SecurityServicesRunning"));
    let vbs = dg.and_then(|d| d.u("VirtualizationBasedSecurityStatus")).map(|v| v == 2);
    let hvci = running.as_ref().map(|r| r.contains(&2));

    let tpm = tpm::read();
    raw.put("TPM Base Services", &tpm);
    // Windows takes five seconds to refuse this class to a standard user, so only ask when it can work.
    // It is for the raw view: everything shown comes from TPM Base Services.
    let tpm_ns = r"root\cimv2\Security\MicrosoftTpm";
    if is_admin() {
        let _ = wmi::fetch(&mut raw, tpm_ns, "SELECT * FROM Win32_Tpm");
    } else {
        raw.put(format!("WMI {tpm_ns} : Win32_Tpm"), wmi::WmiError::Denied.json());
    }

    let product = base.and_then(|b| b.text(5));
    let (chipset, chipset_note) = chipset(product.as_deref(), shared.devices());
    let slots: Vec<&Rec> = t.of(9).collect();
    let m2: Vec<&&Rec> = slots.iter().filter(|s| is_m2(s)).collect();
    // Many boards list M.2 sockets only among their connectors, without saying if they are in use
    let sockets = t.of(8).filter(|r| [4, 6].iter().any(|&o| r.text(o).is_some_and(|n| is_m2_drive_socket(&n)))).count() as u32;
    let nvme = shared.devices().iter().filter(|d| d.id.to_ascii_uppercase().starts_with(r"SCSI\DISK&VEN_NVME")).count() as u32;
    let date = bios.and_then(|b| b.text(8)).and_then(|s| Date::parse(&s));
    let f = Board {
        vendor: base.and_then(|b| b.text(4)).map(|v| short_vendor(&v)),
        product: product.clone(),
        mem_oc: chipset.as_deref().and_then(memory_oc),
        chipset,
        bios_vendor: bios.and_then(|b| b.text(4)),
        bios_version: bios.and_then(|b| b.text(5)),
        bios_date: date.map(|d| d.iso()),
        bios_age_days: date.map(|d| d.age_days()),
        uefi,
        secure_boot,
        secure_boot_certs: certs.clone(),
        tpm: tpm.present,
        tpm_version: tpm.version.clone(),
        vbs,
        hvci,
        m2_slots: if m2.is_empty() { Some(sockets).filter(|&n| n > 0) } else { Some(m2.len() as u32) },
        m2_slots_free: match (m2.is_empty(), sockets) {
            (false, _) => Some(m2.iter().filter(|s| s.u8(7) == Some(3)).count() as u32),
            (_, 0) => None,
            (_, n) => n.checked_sub(nvme),
        },
    };

    let rom = bios.and_then(|b| match b.u8(9)? {
        0xFF => b.u16(0x18).map(|v| (v as u64 & 0x3FFF) << if v >> 14 == 1 { 30 } else { 20 }),
        n => Some((n as u64 + 1) * 65536),
    });
    let service = |n: u64| running.as_ref().map(|r| r.contains(&n));
    let mut sections = vec![
        Section::new(
            "Motherboard",
            vec![
                Row::new("Maker", base.and_then(|b| b.text(4))),
                Row::new("Model", &product),
                Row::new("Revision", base.and_then(|b| b.text(6))),
                Row::new("Chipset", &f.chipset).hint(chipset_note),
                Row::new("Memory overclocking", f.mem_oc.map(|b| if b { "Allowed by the chipset" } else { "Locked by the chipset" }))
                    .hint("Decides whether XMP or EXPO profiles can run above the processor's official memory speed."),
                Row::new("Serial number", base.and_then(|b| b.text(7))).sens(Sens::Serial).mono(),
            ],
        ),
        Section::new(
            "BIOS / UEFI",
            vec![
                Row::new("Vendor", &f.bios_vendor),
                Row::new("Version", &f.bios_version).mono(),
                Row::new("Release date", date.map(|d| d.with_age())),
                Row::new("Chip size", rom.map(bytes)),
                Row::new("SMBIOS version", Some(&t.version).filter(|v| !v.is_empty())),
                Row::flag("Boot mode", uefi, "UEFI", "Legacy / CSM", true),
            ],
        ),
        Section::new(
            "Security",
            vec![
                Row::flag("Secure Boot", secure_boot.or((uefi == Some(false)).then_some(false)), "On", "Off", true),
                Row::new("Secure Boot 2023 certificates", certs.as_deref().map(|c| match c {
                    "Updated" => "Installed",
                    "InProgress" => "Update in progress",
                    "NotStarted" => "Not installed yet",
                    c => c,
                }))
                .status(if certs.as_deref() == Some("Updated") { Status::Ok } else { Status::Warn })
                .hint("Microsoft's original 2011 certificates expired during 2026. The new ones keep Secure Boot receiving updates."),
                match (tpm.present, &tpm.version) {
                    (Some(true), v) => Row::new("TPM", format!("Version {}", v.as_deref().unwrap_or("unknown"))).status(Status::Ok),
                    (Some(false), _) => Row::new("TPM", "Not found or turned off").status(Status::Off),
                    _ => Row::new("TPM", None::<String>),
                },
                Row::new("TPM maker", &tpm.maker),
                Row::new("TPM firmware", &tpm.firmware).mono(),
                Row::new("TPM specification", tpm.specification.as_ref().map(|s| format!("Revision {s}"))),
                Row::flag("Virtualization-based security", vbs, "Running", "Not running", true),
                Row::flag("Memory integrity (HVCI)", hvci, "On", "Off", true)
                    .hint("Blocks unsigned code from the Windows kernel. Can cost a few percent in some games."),
                Row::flag("Credential Guard", service(1), "On", "Off", true),
                Row::flag("Kernel stack protection", service(5), "On", "Off", true),
            ],
        ),
    ];
    if !slots.is_empty() {
        let rows = slots.iter().map(|s| slot_row(s)).collect();
        let mut sec = Section::new("Expansion slots", rows);
        if let (true, Some(n)) = (m2.is_empty(), f.m2_slots) {
            sec.rows.push(Row::new("M.2 sockets for SSDs", match f.m2_slots_free {
                Some(0) => format!("{n}, all in use"),
                Some(k) => format!("{n}, {k} free"),
                None => n.to_string(),
            }).note("Counted from the connectors the BIOS declares and the NVMe drives installed."));
        } else if m2.is_empty() {
            sec = sec.note("This BIOS lists only its PCI Express slots. M.2 sockets are not in its table, so CORE cannot tell whether one is free.");
        }
        sections.push(sec);
    }
    let ports: Vec<Row> = t
        .of(8)
        .filter_map(|r| {
            let name = r.text(6).or_else(|| r.text(4))?;
            Some(Row::new(name, port_type(r.u8(8)?)))
        })
        .collect();
    if !ports.is_empty() {
        sections.push(Section::new("Ports declared by the BIOS", ports).folded());
    }
    Output { sections, facts: f, raw }
}

fn short_vendor(v: &str) -> String {
    let l = v.to_ascii_lowercase();
    for (k, n) in [
        ("asus", "ASUS"),
        ("micro-star", "MSI"),
        ("msi", "MSI"),
        ("gigabyte", "Gigabyte"),
        ("asrock", "ASRock"),
        ("biostar", "Biostar"),
        ("dell", "Dell"),
        ("hewlett", "HP"),
        ("hp", "HP"),
        ("lenovo", "Lenovo"),
        ("acer", "Acer"),
        ("nzxt", "NZXT"),
        ("intel", "Intel"),
    ] {
        if l.starts_with(k) {
            return n.into();
        }
    }
    v.to_string()
}

const CHIPSETS: [&str; 62] = [
    "TRX50", "WRX90", "WRX80", "TRX40", "X870E", "X870", "B850", "B840", "X670E", "X670", "B650E", "B650", "A620", "X570",
    "B550", "A520", "X470", "B450", "X370", "B350", "A320", "X399", "Z890", "B860", "H810", "Q870", "W880", "Z790", "H770",
    "B760", "Z690", "H670", "B660", "H610", "Q670", "W680", "Z590", "H570", "B560", "H510", "W580", "Z490", "H470", "B460",
    "H410", "Z390", "Z370", "H370", "B365", "B360", "H310", "X299", "Z270", "H270", "B250", "Z170", "H170", "B150", "H110",
    "Z97", "H97", "B85",
];

fn chipset(product: Option<&str>, devs: &[pnp::Device]) -> (Option<String>, String) {
    // Intel gives each chipset's LPC/eSPI bridge its own PCI id, which beats reading the label
    let by_id = devs.iter().find_map(|d| {
        let id = d.id.to_ascii_uppercase();
        let dev = id.split("VEN_8086&DEV_").nth(1)?.get(..4)?;
        Some(match dev {
            "7A83" => "Q670",
            "7A84" => "Z690",
            "7A85" => "H670",
            "7A86" => "B660",
            "7A87" => "H610",
            "7A88" => "W680",
            "7A04" => "Z790",
            "7A05" => "H770",
            "7A06" => "B760",
            _ => return None,
        })
    });
    if let Some(c) = by_id {
        return (Some(format!("Intel {c}")), "Identified from the PCI id of the chipset's bus controller.".into());
    }
    let p = product.unwrap_or("").to_ascii_uppercase();
    let hit = CHIPSETS.iter().find(|c| p.contains(**c)).map(|c| {
        let amd = c.starts_with("TRX") || c.starts_with("WRX") || c.starts_with('A') || {
            matches!(*c, "X870E" | "X870" | "B850" | "B840" | "X670E" | "X670" | "B650E" | "B650" | "X570" | "B550" | "X470" | "B450" | "X370" | "B350" | "X399")
        };
        format!("{} {c}", if amd { "AMD" } else { "Intel" })
    });
    (hit, "Read from the motherboard's model name.".into())
}

/// Whether memory may run above the processor's official speed on this chipset.
pub fn memory_oc(chipset: &str) -> Option<bool> {
    let (maker, c) = chipset.split_once(' ')?;
    if maker == "AMD" {
        return Some(true);
    }
    Some(match c.chars().next()? {
        'Z' | 'X' => true,
        _ => matches!(c, "B560" | "H570" | "B660" | "H670" | "B760" | "H770" | "B860" | "W680" | "W880" | "W580"),
    })
}

/// "M.2(SOCKET3)" and "M2_1" are for drives, "M.2(WIFI)" is not.
fn is_m2_drive_socket(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    (n.contains("M.2") || n.contains("M2_") || n == "M2") && !["WIFI", "WI-FI", "CNVI", "KEY E", "KEY-E", "FAN"].iter().any(|x| n.contains(x))
}

/// Memory rules of this board for the collectors that need them.
pub fn chipset_of(shared: &Shared) -> Option<String> {
    chipset(smbios::table().first(2).and_then(|b| b.text(5)).as_deref(), shared.devices()).0
}

/// PCIe generation of the chipset's own lanes, where every one of them is the same.
pub fn chipset_lane_gen(chipset: &str) -> Option<u32> {
    let c = chipset.strip_prefix("Intel ")?;
    let old = c.len() == 4 && matches!(c.as_bytes()[1], b'1'..=b'5') && c != "X299";
    (c == "H610" || old).then_some(3)
}

/// Lanes of the SMBIOS slot at a PCI bus number.
pub fn slot_width_at(bus: u32) -> Option<u32> {
    let r = smbios::table().of(9).find(|r| r.u8(0x0F) == Some(bus as u8) && r.u8(7) == Some(4) && bus > 0)?;
    Some(match r.u8(6)? {
        8 => 1,
        9 => 2,
        10 => 4,
        11 => 8,
        12 => 12,
        13 => 16,
        _ => return None,
    })
}

fn is_m2(s: &Rec) -> bool {
    matches!(s.u8(5), Some(0x15..=0x17)) || s.text(4).is_some_and(|n| n.to_ascii_uppercase().contains("M.2") || n.to_ascii_uppercase().contains("M2_"))
}

fn slot_row(s: &Rec) -> Row {
    let width = match s.u8(6) {
        Some(8) => " · x1",
        Some(9) => " · x2",
        Some(10) => " · x4",
        Some(11) => " · x8",
        Some(12) => " · x12",
        Some(13) => " · x16",
        _ => "",
    };
    let (state, st) = match s.u8(7) {
        Some(3) => ("Free", Status::Off),
        Some(4) => ("In use", Status::Ok),
        Some(5) => ("Unavailable", Status::Off),
        _ => ("Unknown", Status::Off),
    };
    Row::new(s.text(4).unwrap_or_else(|| "Slot".into()), format!("{state}{width}")).status(st)
}

fn port_type(t: u8) -> &'static str {
    match t {
        0x08 => "FireWire",
        0x09 => "PC Card",
        0x0D => "Keyboard",
        0x0E => "Mouse",
        0x10 => "USB",
        0x1C => "Video",
        0x1D => "Audio",
        0x1E => "Modem",
        0x1F => "Network",
        0x20 => "SATA",
        0x21 => "SAS",
        0x22 => "Multi-function",
        0x23 => "Thunderbolt",
        _ => "Internal header",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chipsets() {
        assert_eq!(chipset(Some("PRIME H610M-K D4 ARGB"), &[]).0.as_deref(), Some("Intel H610"));
        assert_eq!(chipset(Some("ROG STRIX X670E-E GAMING WIFI"), &[]).0.as_deref(), Some("AMD X670E"));
        assert_eq!(chipset(Some("MAG B650 TOMAHAWK WIFI"), &[]).0.as_deref(), Some("AMD B650"));
        assert_eq!(chipset(Some("20XW0026US"), &[]).0, None);
        assert_eq!(memory_oc("Intel H610"), Some(false));
        assert_eq!(memory_oc("Intel B660"), Some(true));
        assert_eq!(memory_oc("Intel Z790"), Some(true));
        assert_eq!(memory_oc("Intel B460"), Some(false));
        assert_eq!(memory_oc("AMD A620"), Some(true));
    }
}
