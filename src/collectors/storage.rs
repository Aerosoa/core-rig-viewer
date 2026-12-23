use super::{gpu::link_text, Shared};
use crate::facts::{Drive, Part, Storage, Volume};
use crate::model::{Output, Raw, Row, Section, Sens, Status};
use crate::util::{bytes, bytes_marketing, commas, wide};
use crate::win::disk::{self, NvmeHealth, NvmeIdentity};
use crate::win::reg::{self, Root};
use crate::win::wmi::{Obj, Wmi, WmiError};
use crate::win::{is_admin, pnp};
use windows::core::PCWSTR;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::PropertiesSystem::PSGetPropertyKeyFromName;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};

const NS: &str = r"root\Microsoft\Windows\Storage";

pub fn collect(shared: &Shared) -> Output<Storage> {
    let mut raw = Raw::default();
    let chipset_gen = super::board::chipset_of(shared).as_deref().and_then(super::board::chipset_lane_gen);
    // One connection for the whole storage namespace
    let w = Wmi::open(NS);
    let mut q = |class: &str| -> Vec<Obj> {
        let r = match &w {
            Ok(w) => w.query(&format!("SELECT * FROM {class}")),
            Err(e) => Err(e.clone()),
        };
        match &r {
            Ok(v) => raw.put(format!("WMI {NS} : {class}"), v),
            Err(e) => raw.put(format!("WMI {NS} : {class}"), e.json()),
        }
        r.unwrap_or_default()
    };
    let phys = q("MSFT_PhysicalDisk");
    let disks = q("MSFT_Disk");
    let parts = q("MSFT_Partition");
    let vols = q("MSFT_Volume");
    let counters = if is_admin() { q("MSFT_StorageReliabilityCounter") } else { vec![] };
    let legacy = crate::win::wmi::fetch(&mut raw, r"root\cimv2", "SELECT * FROM Win32_DiskDrive").unwrap_or_default();
    if !is_admin() {
        raw.put(format!("WMI {NS} : MSFT_StorageReliabilityCounter"), WmiError::Denied.json());
    }
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let trim_os = reg::dword(Root::Machine, r"SYSTEM\CurrentControlSet\Control\FileSystem", "DisableDeleteNotification").map(|v| v == 0);

    let mut f = Storage::default();
    let mut sections = vec![];
    let mut order: Vec<&Obj> = phys.iter().collect();
    order.sort_by_key(|p| p.u("DeviceId").unwrap_or(99));
    for p in order {
        let Some(index) = p.u("DeviceId").map(|v| v as u32) else { continue };
        let disk = disks.iter().find(|d| d.u("Number") == Some(index as u64));
        let old = legacy.iter().find(|d| d.u("Index") == Some(index as u64));
        let bus = bus_name(p.u("BusType").unwrap_or(0));
        let health = disk::nvme_health(index);
        let ident = disk::nvme_identity(index);
        if let Some(h) = &health {
            raw.put(format!("NVMe SMART / health log : drive {index}"), h);
        }
        if let Some(i) = &ident {
            raw.put(format!("NVMe identify controller : drive {index}"), i);
        }
        let counter = counters.iter().find(|c| c.u("DeviceId") == Some(index as u64));
        // The NVMe link belongs to the controller, one level above the disk
        let link = (bus == "NVMe")
            .then(|| old.and_then(|o| o.s("PNPDeviceID")).and_then(|id| pnp::locate(&id)).and_then(pnp::parent).and_then(|c| {
                let mut l = pnp::pcie_link(c)?;
                if l.slot_gen.is_none() && pnp::on_intel_chipset(c) {
                    l.slot_gen = chipset_gen;
                }
                Some(l)
            }))
            .flatten();
        let d = drive(p, disk, bus, index, &health, &ident, counter, link, &parts, &vols, trim_os);
        sections.push(drive_section(&d, p, disk, &health, &ident, counter, trim_os));
        f.drives.push(d);
    }
    for v in &vols {
        let (Some(letter), Some(size)) = (letter(v), v.u("Size").filter(|&s| s > 0)) else { continue };
        let part = parts.iter().find(|p| self::letter(p).as_deref() == Some(&letter));
        let root = format!("{letter}\\");
        f.volumes.push(Volume {
            system: letter.eq_ignore_ascii_case(&sys),
            label: v.s("FileSystemLabel"),
            fs: v.s("FileSystem"),
            size,
            free: v.u("SizeRemaining").unwrap_or(0),
            removable: v.u("DriveType") == Some(2),
            drive: part.and_then(|p| p.u("DiskNumber")).map(|n| n as u32),
            encryption: None,
            letter: root.trim_end_matches('\\').to_string(),
        });
    }
    f.volumes.sort_by(|a, b| (!a.system, &a.letter).cmp(&(!b.system, &b.letter)));
    encryption(&mut f.volumes);
    f.total = f.volumes.iter().filter(|v| !v.removable).map(|v| v.size).sum();
    f.free = f.volumes.iter().filter(|v| !v.removable).map(|v| v.free).sum();

    let vol_rows = f
        .volumes
        .iter()
        .map(|v| {
            let name = match &v.label {
                Some(l) => format!("{} ({l})", v.letter),
                None => v.letter.clone(),
            };
            let pct = v.free as f64 / v.size as f64 * 100.0;
            let mut n = vec![v.fs.clone().unwrap_or_else(|| "Unknown file system".into())];
            if v.system {
                n.push("Windows drive".into());
            }
            if let Some(e) = &v.encryption {
                n.push(e.clone());
            }
            Row::new(name, format!("{} free of {} ({pct:.0}%)", bytes(v.free), bytes(v.size)))
                .status(if pct < 10.0 { Status::Bad } else if pct < 15.0 { Status::Warn } else { Status::Ok })
                .note(n.join(" · "))
        })
        .collect();
    let mut all = vec![
        Section::new(
            "Summary",
            vec![
                Row::new("Drives installed", f.drives.len()),
                Row::new("Total space", bytes(f.total)).note("All fixed volumes that have a drive letter."),
                Row::new("Free space", format!("{} ({:.0}%)", bytes(f.free), if f.total > 0 { f.free as f64 / f.total as f64 * 100.0 } else { 0.0 })),
                Row::flag("TRIM enabled in Windows", trim_os, "Yes", "No", true).hint("Lets SSDs clean up deleted data so they stay fast."),
            ],
        ),
        Section::new("Volumes", vol_rows),
    ];
    all.append(&mut sections);
    Output { sections: all, facts: f, raw }
}

fn bus_name(t: u64) -> &'static str {
    match t {
        1 => "SCSI",
        3 => "ATA",
        7 => "USB",
        8 => "RAID",
        9 => "iSCSI",
        10 => "SAS",
        11 => "SATA",
        12 => "SD card",
        13 => "eMMC",
        14 | 15 => "Virtual",
        16 => "Storage Spaces",
        17 => "NVMe",
        19 => "UFS",
        _ => "Unknown",
    }
}

fn letter(o: &Obj) -> Option<String> {
    let c = match o.0.get("DriveLetter")? {
        serde_json::Value::Number(n) => char::from_u32(n.as_u64()? as u32)?,
        serde_json::Value::String(s) => s.chars().next()?,
        _ => return None,
    };
    c.is_ascii_alphabetic().then(|| format!("{c}:"))
}

#[allow(clippy::too_many_arguments)]
fn drive(
    p: &Obj,
    disk: Option<&Obj>,
    bus: &str,
    index: u32,
    h: &Option<NvmeHealth>,
    id: &Option<NvmeIdentity>,
    counter: Option<&Obj>,
    link: Option<crate::facts::PcieLink>,
    parts: &[Obj],
    vols: &[Obj],
    trim_os: Option<bool>,
) -> Drive {
    let status = p.u("HealthStatus");
    let trim_dev = disk::trim_supported(index);
    let mut list: Vec<Part> = parts
        .iter()
        .filter(|x| x.u("DiskNumber") == Some(index as u64))
        .map(|x| {
            let paths = x.strs("AccessPaths");
            let vol = vols.iter().find(|v| v.s("Path").is_some_and(|p| paths.contains(&p)));
            Part {
                number: x.u("PartitionNumber").unwrap_or(0) as u32,
                kind: part_kind(x),
                letter: letter(x),
                label: vol.and_then(|v| v.s("FileSystemLabel")),
                fs: vol.and_then(|v| v.s("FileSystem")),
                size: x.u("Size").unwrap_or(0),
                free: vol.and_then(|v| v.u("SizeRemaining")),
            }
        })
        .collect();
    list.sort_by_key(|p| p.number);
    Drive {
        index,
        model: p.s("FriendlyName").or_else(|| p.s("Model")).unwrap_or_else(|| format!("Drive {index}")),
        bus: bus.into(),
        media: match p.u("MediaType") {
            Some(3) => "HDD",
            Some(4) => "SSD",
            Some(5) => "Storage-class memory",
            _ if bus == "NVMe" => "SSD",
            _ if bus == "USB" || bus == "SD card" => "Removable",
            _ => "Unknown",
        }
        .into(),
        size: p.u("Size").unwrap_or(0),
        removable: matches!(bus, "USB" | "SD card"),
        boot: disk.and_then(|d| d.b("IsBoot")).unwrap_or(false),
        healthy: status.map(|s| s == 0),
        health: status.map(|s| match s { 0 => "Healthy", 1 => "Warning", 2 => "Unhealthy", _ => "Unknown" }.into()),
        temp_c: h.as_ref().map(|h| h.temperature_c).or_else(|| disk::temperature(index)).or_else(|| {
            counter.and_then(|c| c.u("Temperature")).filter(|&t| t > 0 && t < 150).map(|t| t as i64)
        }),
        temp_warn_c: id.as_ref().and_then(|i| i.warning_temp_c),
        wear_used: h.as_ref().map(|h| h.percentage_used as u32).or_else(|| counter.and_then(|c| c.u("Wear")).map(|v| v as u32)),
        spare: h.as_ref().map(|h| h.available_spare_pct as u32),
        hours: h.as_ref().map(|h| h.power_on_hours).or_else(|| counter.and_then(|c| c.u("PowerOnHours")).filter(|&v| v > 0)),
        written: h.as_ref().map(|h| h.bytes_written),
        media_errors: h.as_ref().map(|h| h.media_errors).or_else(|| counter.and_then(|c| c.u("ReadErrorsUncorrected"))),
        critical_warning: h.as_ref().map(|h| h.critical_warning as u32),
        trim: trim_dev.map(|t| t && trim_os != Some(false)),
        link,
        parts: list,
    }
}

fn part_kind(p: &Obj) -> String {
    let gpt = p.s("GptType").unwrap_or_default().to_ascii_lowercase();
    match gpt.trim_matches(['{', '}']) {
        "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" => "EFI system".into(),
        "e3c9e316-0b5c-4db8-817d-f92df00215ae" => "Microsoft reserved".into(),
        "de94bba4-06d1-4d40-a16a-bfd50179d6ac" => "Recovery".into(),
        "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7" => "Data".into(),
        "0fc63daf-8483-4772-8e79-3d69d8477de4" => "Linux".into(),
        "7c3457ef-0000-11aa-aa11-00306543ecac" => "Apple APFS".into(),
        "48465300-0000-11aa-aa11-00306543ecac" => "Apple HFS+".into(),
        "" => match p.u("MbrType") {
                        Some(0x82 | 0x83) => "Linux".into(),
            Some(0xEF) => "EFI system".into(),
            _ => "Data".into(),
        },
        _ => "Other".into(),
    }
}

fn drive_section(
    d: &Drive,
    p: &Obj,
    disk: Option<&Obj>,
    h: &Option<NvmeHealth>,
    id: &Option<NvmeIdentity>,
    counter: Option<&Obj>,
    trim_os: Option<bool>,
) -> Section {
    let why = match (d.bus.as_str(), is_admin()) {
        ("USB" | "SD card", _) => "This drive's USB controller does not pass health data through.",
        _ => "The drive does not report this value.",
    };
    // Non-NVMe internal drives only answer elevated programs
    let locked = !d.removable && h.is_none() && !is_admin();
    let health = |k: &str, v: Option<String>| match v {
        Some(v) => Row::new(k, v),
        None if locked => Row::admin(k),
        None => Row::na(k, why),
    };
    let num = |n: Option<u64>| n.map(commas);
    let link = d.link.clone().unwrap_or_default();
    let temp_status = match (d.temp_c, d.temp_warn_c.unwrap_or(75)) {
        (Some(t), w) if t >= w => Status::Bad,
        (Some(t), w) if t >= w - 8 => Status::Warn,
        _ => Status::Ok,
    };
    let smart = match h {
        Some(h) if h.critical_warning != 0 => Row::new("SMART status", critical(h.critical_warning)).status(Status::Bad),
        Some(_) => Row::new("SMART status", "Passed").status(Status::Ok).note("The drive's own health log reports no critical warnings."),
        None => match d.healthy {
            Some(ok) => Row::new("Health", &d.health).status(if ok { Status::Ok } else { Status::Bad }).note("Overall state as judged by Windows."),
            None => health("SMART status", None),
        },
    };
    let mut rows = vec![
        Row::new("Capacity", format!("{} (sold as {})", bytes(d.size), bytes_marketing(d.size))),
        Row::new("Type", format!("{} {}", d.bus, d.media)),
        Row::new("Firmware", id.as_ref().map(|i| i.firmware.clone()).or_else(|| p.s("FirmwareVersion"))).mono(),
        Row::new("Serial number", id.as_ref().map(|i| i.serial.clone()).or_else(|| p.s("SerialNumber"))).sens(Sens::Serial).mono(),
        smart,
        health("Temperature", d.temp_c.map(|t| format!("{t} °C"))).status(temp_status).live(format!("drive:{}:temp", d.index)),
    ];
    if d.media != "HDD" {
        rows.push(health("Life used", d.wear_used.map(|w| format!("{w}%"))).status(match d.wear_used {
            Some(90..) => Status::Bad,
            Some(75..) => Status::Warn,
            _ => Status::Ok,
        }));
    }
    rows.push(health("Power-on time", d.hours.map(|n| format!("{} hours ({} days)", commas(n), commas(n / 24)))));
    if let Some(h) = h {
        rows.extend([
            Row::new("Data written", bytes(h.bytes_written)),
            Row::new("Data read", bytes(h.bytes_read)),
            Row::new("Spare blocks left", format!("{}% (alarm at {}%)", h.available_spare_pct, h.spare_threshold_pct))
                .status(if h.available_spare_pct <= h.spare_threshold_pct { Status::Bad } else { Status::Ok }),
            Row::new("Media errors", num(Some(h.media_errors))).status(if h.media_errors > 0 { Status::Bad } else { Status::Ok }),
            Row::new("Power cycles", num(Some(h.power_cycles))),
            Row::new("Unsafe shutdowns", num(Some(h.unsafe_shutdowns))).note("Power was cut before the drive could finish. Common after crashes or forced power-offs."),
            Row::new("Time above warning temperature", format!("{} minutes", commas(h.minutes_above_warning_temp as u64))),
        ]);
    } else {
        rows.push(health("Uncorrected read errors", counter.and_then(|c| c.u("ReadErrorsUncorrected")).map(commas)));
        rows.push(health("Start/stop count", counter.and_then(|c| c.u("StartStopCycleCount")).map(commas)));
    }
    if let Some(i) = id {
        rows.push(Row::new("NVMe version", &i.nvme_version));
        rows.push(Row::new("Warning / critical temperature", match (i.warning_temp_c, i.critical_temp_c) {
            (Some(a), Some(b)) => Some(format!("{a} °C / {b} °C")),
            _ => None,
        }));
    }
    if d.link.is_some() {
        rows.push(Row::new("PCIe link", link_text(link.gen, link.width)));
        rows.push(Row::new("Drive supports", link_text(link.max_gen, link.max_width)));
        rows.push(match (link.slot_gen, link.max_gen) {
            (Some(s), Some(m)) if s < m => Row::new("Slot supports", link_text(link.slot_gen, link.slot_width))
                .note("The socket this drive sits in is the limit, not a setting. The drive is running as fast as this board allows."),
            _ => Row::new("Slot supports", link_text(link.slot_gen, link.slot_width)).missing("The motherboard does not report the speed of its M.2 sockets. The manual lists it."),
        });
    }
    if d.media == "HDD" {
        rows.push(Row::new("Rotation speed", p.u("SpindleSpeed").filter(|&s| s > 0 && s < 100_000).map(|s| format!("{} RPM", commas(s)))));
    } else if !d.removable {
        rows.push(match d.trim {
            Some(true) => Row::new("TRIM", "Active").status(Status::Ok),
            Some(false) if trim_os == Some(false) => Row::new("TRIM", "Turned off in Windows").status(Status::Off),
            Some(false) => Row::new("TRIM", "Not supported by the drive").status(Status::Off),
            None => Row::na("TRIM", why),
        });
    }
    rows.push(Row::new("Partition style", disk.and_then(|d| d.u("PartitionStyle")).map(|s| match s { 1 => "MBR", 2 => "GPT", _ => "Not initialized" })));
    rows.push(Row::new("Sector size", match (p.u("LogicalSectorSize"), p.u("PhysicalSectorSize")) {
        (Some(a), Some(b)) => Some(format!("{a} B logical, {b} B physical")),
        _ => None,
    }));
    for x in &d.parts {
        let name = match (&x.letter, &x.label) {
            (Some(l), _) => format!("Partition {} ({l})", x.number),
            _ => format!("Partition {}", x.number),
        };
        let mut v = vec![bytes(x.size), x.kind.clone()];
        v.extend(x.fs.clone());
        rows.push(Row::new(name, v.join(" · ")).hint(x.free.map(|f| format!("{} free", bytes(f))).unwrap_or_else(|| "Windows does not mount this partition.".into())));
    }
    Section::new(&d.model, rows).sub(format!("Drive {} · {} · {}{}", d.index, d.bus, bytes_marketing(d.size), if d.boot { " · Windows drive" } else { "" }))
}

fn critical(b: u8) -> String {
    let all = [
        (1, "spare blocks are low"),
        (2, "temperature out of range"),
        (4, "reliability is degraded"),
        (8, "drive is read-only"),
        (16, "backup power failed"),
    ];
    format!("Warning: {}", all.iter().filter(|(m, _)| b & m != 0).map(|x| x.1).collect::<Vec<_>>().join(", "))
}

/// BitLocker state as File Explorer shows it. Works without elevation.
fn encryption(vols: &mut [Volume]) {
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // shell items want an apartment
        let mut key = Default::default();
        let name = wide("System.Volume.BitLockerProtection");
        if PSGetPropertyKeyFromName(PCWSTR(name.as_ptr()), &mut key).is_ok() {
            for v in vols {
                let path = wide(&format!("{}\\", v.letter));
                let item: windows::core::Result<IShellItem2> = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None);
                v.encryption = item.and_then(|i| i.GetInt32(&key)).ok().and_then(|s| {
                    Some(match s {
                        1 | 6 => "BitLocker on".to_string(),
                        2 => "Not encrypted".into(),
                        3 => "BitLocker encrypting".into(),
                        4 => "BitLocker decrypting".into(),
                        5 => "BitLocker suspended".into(),
                        8 => "BitLocker waiting for activation".into(),
                        _ => return None,
                    })
                });
            }
        }
        if init.is_ok() {
            CoUninitialize();
        }
    }
}
