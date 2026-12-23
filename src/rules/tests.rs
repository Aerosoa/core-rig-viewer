//! Rules checked against made-up PCs, because no single real one triggers them all.
use super::*;
use crate::facts::*;
use crate::util::Date;

const GB: u64 = 1 << 30;

fn days_ago(n: i64) -> Option<String> {
    Some(Date::from_unix(crate::util::now_unix() - n * 86400).iso())
}

/// A tidy desktop on which no rule should fire.
fn healthy() -> Facts {
    let slot = |label: &str, ch: &str| Slot {
        label: label.into(),
        channel: Some(ch.into()),
        filled: true,
        capacity: Some(16 * GB),
        maker: Some("Kingston".into()),
        part: Some("KF560C36-16".into()),
        kind: Some("DDR5".into()),
        form: Some("DIMM".into()),
        speed: Some(6000),
        jedec: Some(4800),
        rated: Some(6000),
    };
    Facts {
        overview: Some(Overview {
            os_name: "Windows 11 Pro".into(),
            os_version: Some("25H2".into()),
            build: 26200,
            build_full: "26200.1".into(),
            arch: "64-bit".into(),
            hostname: "TEST".into(),
            uptime_s: 3600,
            ..Default::default()
        }),
        cpu: Some(Cpu {
            name: "AMD Ryzen 7 7800X3D".into(),
            vendor: "AMD".into(),
            cores: 8,
            threads: 16,
            virtualization: Some(true),
            ..Default::default()
        }),
        gpu: Some(Gpus {
            list: vec![Gpu {
                name: "NVIDIA GeForce RTX 4070".into(),
                vendor: "NVIDIA".into(),
                kind: "discrete".into(),
                luid: "1".into(),
                vram: 12 * GB,
                driver: Some("600.00".into()),
                driver_date: days_ago(20),
                driver_age_days: Some(20),
                hags_supported: Some(true),
                hags_enabled: Some(true),
                rebar: Some(true),
                bar_bytes: Some(12 * GB),
                link: Some(PcieLink { gen: Some(1), width: Some(16), max_gen: Some(4), max_width: Some(16), slot_gen: Some(4), slot_width: Some(16), wired_width: None }),
                ..Default::default()
            }],
        }),
        memory: Some(Memory {
            installed: 32 * GB,
            usable: 32 * GB,
            ddr: Some("DDR5".into()),
            speed: Some(6000),
            rated: Some(6000),
            channels: Some(2),
            slots: vec![slot("A2", "A"), slot("B2", "B")],
            slots_used: 2,
            max_capacity: Some(192 * GB),
            used_percent: 30,
            ..Default::default()
        }),
        board: Some(Board {
            vendor: Some("MSI".into()),
            product: Some("MAG B650 TOMAHAWK WIFI".into()),
            chipset: Some("AMD B650".into()),
            bios_version: Some("1.H0".into()),
            bios_date: days_ago(100),
            bios_age_days: Some(100),
            uefi: Some(true),
            secure_boot: Some(true),
            secure_boot_certs: Some("Updated".into()),
            tpm: Some(true),
            tpm_version: Some("2.0".into()),
            mem_oc: Some(true),
            m2_slots: Some(3),
            m2_slots_free: Some(2),
            ..Default::default()
        }),
        storage: Some(Storage {
            drives: vec![Drive {
                index: 0,
                model: "Samsung SSD 990 PRO 1TB".into(),
                bus: "NVMe".into(),
                media: "SSD".into(),
                size: 1_000_204_886_016,
                boot: true,
                healthy: Some(true),
                temp_c: Some(45),
                wear_used: Some(1),
                spare: Some(100),
                critical_warning: Some(0),
                media_errors: Some(0),
                trim: Some(true),
                link: Some(PcieLink { gen: Some(4), width: Some(4), max_gen: Some(4), max_width: Some(4), slot_gen: Some(5), slot_width: Some(4), wired_width: None }),
                ..Default::default()
            }],
            volumes: vec![Volume { letter: "C:".into(), size: 900 * GB, free: 500 * GB, system: true, drive: Some(0), fs: Some("NTFS".into()), ..Default::default() }],
            total: 900 * GB,
            free: 500 * GB,
        }),
        displays: Some(Displays {
            list: vec![Display {
                name: "LG 27GP850".into(),
                gpu_luid: "1".into(),
                connection: "DisplayPort".into(),
                width: 2560,
                height: 1440,
                native_width: Some(2560),
                native_height: Some(1440),
                hz: 164.96,
                max_hz: Some(165.0),
                ..Default::default()
            }],
        }),
        network: Some(Network {
            adapters: vec![Adapter {
                name: "Ethernet".into(),
                device: "Realtek Gaming 2.5GbE".into(),
                kind: "ethernet".into(),
                index: 5,
                physical: true,
                up: true,
                link_bps: Some(2_500_000_000),
                max_bps: Some(2_500_000_000),
                speed_setting_auto: Some(true),
                ..Default::default()
            }],
        }),
        power: Some(Power { plan: Some("Balanced".into()), plan_kind: "balanced".into(), cpu_max: Some(100), cpu_limit_percent: Some(100), on_ac: Some(true), ..Default::default() }),
        peripherals: Some(Peripherals::default()),
        system: Some(System {
            game_mode: Some(true),
            firewall: Some(true),
            antivirus: Some(true),
            pagefile_auto: Some(true),
            pagefile_bytes: Some(8 * GB),
            drivers: vec![Driver { role: "Network".into(), device: "Realtek Gaming 2.5GbE".into(), age_days: Some(300), version: Some("11".into()), ..Default::default() }],
            ..Default::default()
        }),
    }
}

/// Changes one thing on the healthy PC and returns the one finding it must cause.
fn only(change: impl FnOnce(&mut Facts)) -> Finding {
    let mut f = healthy();
    change(&mut f);
    let a = analyze(&f);
    let ids: Vec<_> = a.findings.iter().map(|x| x.id.clone()).collect();
    assert_eq!(ids.len(), 1, "expected one finding, got {ids:?}");
    a.findings.into_iter().next().unwrap()
}

macro_rules! part {
    ($f:ident . $m:ident) => {
        $f.$m.as_mut().unwrap()
    };
}

#[test]
fn a_healthy_pc_has_no_findings() {
    let a = analyze(&healthy());
    assert!(a.findings.is_empty(), "{:#?}", a.findings);
    assert_eq!(a.score(&[]), 100);
    assert!(a.passed.len() > 20, "only {} checks passed", a.passed.len());
}

#[test]
fn nothing_is_claimed_before_facts_arrive() {
    let a = analyze(&Facts::default());
    assert!(a.findings.is_empty() && a.passed.is_empty() && a.unknown.is_empty());
}

#[test]
fn missing_values_never_become_warnings() {
    // Everything collected, nothing readable: that is ignorance, not a problem
    let f = Facts {
        overview: Some(Overview { os_name: "Windows 11 Pro".into(), build: 99999, ..Default::default() }),
        cpu: Some(Default::default()),
        gpu: Some(Gpus { list: vec![Gpu { name: "Card".into(), vendor: "NVIDIA".into(), kind: "discrete".into(), ..Default::default() }] }),
        memory: Some(Default::default()),
        board: Some(Default::default()),
        storage: Some(Storage { drives: vec![Drive { model: "Disk".into(), ..Default::default() }], ..Default::default() }),
        displays: Some(Displays { list: vec![Display { name: "Screen".into(), hz: 60.0, ..Default::default() }] }),
        network: Some(Network { adapters: vec![Adapter { kind: "ethernet".into(), physical: true, up: true, ..Default::default() }] }),
        power: Some(Default::default()),
        peripherals: Some(Default::default()),
        system: Some(Default::default()),
    };
    let a = analyze(&f);
    let ids: Vec<_> = a.findings.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, Vec::<&str>::new());
    assert!(!a.unknown.is_empty());
}

#[test]
fn memory_below_its_rating() {
    let x = only(|f| {
        let m = part!(f.memory);
        m.speed = Some(4800);
        m.slots.iter_mut().for_each(|s| s.speed = Some(4800));
    });
    assert_eq!((x.id.as_str(), x.severity), ("mem-speed", Severity::Warning));
    assert!(x.detected.contains("4800") && x.target.contains("6000"));
    let text = serde_json::to_string(&x.guide).unwrap();
    assert!(text.contains("EXPO button") && text.contains("tap Del repeatedly") && text.contains("MSI MAG B650"), "{text}");
}

#[test]
fn locked_board_is_not_blamed_for_memory_speed() {
    let mut f = healthy();
    part!(f.board).mem_oc = Some(false);
    part!(f.memory).speed = Some(4800);
    let a = analyze(&f);
    assert!(!a.findings.iter().any(|x| x.id == "mem-speed" && x.severity <= Severity::Warning), "{:?}", a.findings);
}

#[test]
fn single_channel_and_mixed_modules() {
    let x = only(|f| {
        let m = part!(f.memory);
        m.channels = Some(1);
        m.slots[1] = Slot { label: "B2".into(), channel: Some("B".into()), ..Default::default() };
        m.slots_used = 1;
        m.installed = 16 * GB;
        m.usable = 16 * GB;
    });
    assert_eq!(x.id, "mem-channels");
    let x = only(|f| {
        part!(f.memory).slots[1].capacity = Some(8 * GB);
        part!(f.memory).slots[1].part = Some("OTHER".into());
    });
    assert_eq!(x.id, "mem-mixed");
}

#[test]
fn display_below_its_refresh_rate() {
    let x = only(|f| part!(f.displays).list[0].hz = 60.0);
    assert_eq!((x.severity, x.level), (Severity::Warning, Level::High));
    assert!(x.title.contains("LG 27GP850"));
    assert_eq!((x.detected.as_str(), x.target.as_str()), ("60 Hz", "165 Hz"));
    // 164.96 and 165 are the same mode
    assert!(analyze(&healthy()).passed.iter().any(|c| c.id.starts_with("disp-refresh")));
}

#[test]
fn display_resolution_and_port() {
    let x = only(|f| {
        let d = &mut part!(f.displays).list[0];
        (d.width, d.height) = (1920, 1080);
    });
    assert!(x.id.starts_with("disp-native"));
    let rotated = {
        let mut f = healthy();
        let d = &mut part!(f.displays).list[0];
        (d.width, d.height, d.rotation) = (1440, 2560, 90);
        analyze(&f)
    };
    assert!(rotated.findings.is_empty(), "a portrait monitor is not a wrong resolution");
    let x = only(|f| {
        part!(f.gpu).list.push(Gpu { name: "AMD Radeon Graphics".into(), vendor: "AMD".into(), kind: "integrated".into(), luid: "2".into(), driver_age_days: Some(10), ..Default::default() });
        part!(f.displays).list[0].gpu_luid = "2".into();
    });
    assert!(x.id.starts_with("disp-port"));
}

#[test]
fn graphics_card_lanes() {
    let link = |f: &mut Facts, c: fn(&mut PcieLink)| c(part!(f.gpu).list[0].link.as_mut().unwrap());
    let x = only(|f| link(f, |l| l.width = Some(4)));
    assert_eq!((x.severity, x.level), (Severity::Warning, Level::High));
    assert_eq!((x.detected.as_str(), x.target.as_str()), ("x4", "x16"));
    // A card wired for eight lanes is at full width at x8
    let mut f = healthy();
    link(&mut f, |l| (l.width, l.wired_width) = (Some(8), Some(8)));
    assert!(analyze(&f).findings.is_empty());
    // An idle card drops to generation 1 to save power. That is not a fault
    link(&mut f, |l| l.gen = Some(1));
    assert!(analyze(&f).findings.is_empty());
    // Eight lanes on an old slot is worth knowing, but costs no points
    link(&mut f, |l| l.slot_gen = Some(3));
    let a = analyze(&f);
    assert_eq!((a.findings.len(), a.findings[0].severity, a.score(&[])), (1, Severity::Upgrade, 100));
}

#[test]
fn resizable_bar_only_on_cards_that_have_it() {
    let x = only(|f| {
        part!(f.gpu).list[0].rebar = Some(false);
        part!(f.gpu).list[0].bar_bytes = Some(256 << 20);
    });
    assert!(x.id.starts_with("gpu-rebar") && x.detected.contains("256 MB"), "{x:?}");
    let mut f = healthy();
    let g = &mut part!(f.gpu).list[0];
    (g.name, g.rebar) = ("NVIDIA GeForce RTX 2060".into(), Some(false));
    assert!(analyze(&f).findings.is_empty());
}

#[test]
fn graphics_driver_age_and_scheduling() {
    let age = |n: i64| {
        only(move |f| {
            let g = &mut part!(f.gpu).list[0];
            (g.driver_age_days, g.driver_date) = (Some(n), days_ago(n));
        })
    };
    assert_eq!(age(154).severity, Severity::Optimization);
    assert_eq!(age(400).severity, Severity::Warning);
    let x = only(|f| part!(f.gpu).list[0].hags_enabled = Some(false));
    assert!(x.id.starts_with("gpu-hags") && x.why.contains("Frame Generation"));
}

#[test]
fn storage_space_health_and_heat() {
    let free = |gb: u64| only(move |f| part!(f.storage).volumes[0].free = gb * GB);
    assert_eq!(free(120).severity, Severity::Warning); // 13%
    assert_eq!(free(20).severity, Severity::Critical);
    let x = only(|f| part!(f.storage).drives[0].media_errors = Some(3));
    assert_eq!((x.severity, x.id.starts_with("stor-health")), (Severity::Critical, true));
    let x = only(|f| part!(f.storage).drives[0].wear_used = Some(92));
    assert_eq!(x.severity, Severity::Warning);
    let x = only(|f| part!(f.storage).drives[0].temp_c = Some(72));
    assert!(x.id.starts_with("stor-temp"));
    let x = only(|f| part!(f.storage).drives[0].trim = Some(false));
    assert_eq!(x.id, "stor-trim");
    let x = only(|f| {
        let d = &mut part!(f.storage).drives[0];
        (d.media, d.bus, d.link, d.trim) = ("HDD".into(), "SATA".into(), None, None);
        part!(f.board).m2_slots_free = Some(0);
    });
    assert_eq!(x.id, "stor-hdd");
}

#[test]
fn drive_link_blames_the_right_part() {
    let set = |g: u32, slot: Option<u32>| {
        let mut f = healthy();
        let l = part!(f.storage).drives[0].link.as_mut().unwrap();
        (l.gen, l.slot_gen) = (Some(g), slot);
        analyze(&f)
    };
    assert!(set(3, Some(3)).findings.is_empty(), "the socket is the limit");
    assert_eq!(set(3, Some(4)).findings.len(), 1, "the drive could go faster here");
    let a = set(3, None);
    assert!(a.findings.is_empty() && a.unknown.iter().any(|c| c.id.starts_with("stor-link")));
}

#[test]
fn ethernet_below_its_speed() {
    let x = only(|f| {
        let a = &mut part!(f.network).adapters[0];
        (a.link_bps, a.max_bps) = (Some(100_000_000), Some(1_000_000_000));
    });
    assert_eq!((x.severity, x.level), (Severity::Warning, Level::High));
    assert_eq!((x.detected.as_str(), x.target.as_str()), ("100 Mbps", "1 Gbps"));
    assert!(x.title.contains("a tenth") && x.impact.contains("12 MB/s"), "{x:?}");
    let has_fixed = |x: &Finding| x.guide.steps.iter().any(|s| s.body.contains("Auto Negotiation"));
    assert!(!has_fixed(&x), "the speed is already automatic");
    let x = only(|f| {
        let a = &mut part!(f.network).adapters[0];
        (a.link_bps, a.speed_setting_auto, a.speed_setting) = (Some(1_000_000_000), Some(false), Some("1.0 Gbps Full Duplex".into()));
    });
    assert!(has_fixed(&x));
}

#[test]
fn firmware_security() {
    let x = only(|f| part!(f.board).secure_boot = Some(false));
    assert_eq!(x.id, "sec-secureboot");
    let x = only(|f| (part!(f.board).uefi, part!(f.board).secure_boot) = (Some(false), Some(false)));
    assert_eq!(x.id, "sec-uefi"); // one cause, one piece of advice
    let x = only(|f| (part!(f.board).tpm, part!(f.board).tpm_version) = (Some(false), None));
    assert_eq!(x.id, "sec-tpm");
    let x = only(|f| part!(f.board).secure_boot_certs = Some("NotStarted".into()));
    assert_eq!(x.id, "sec-certs");
    let x = only(|f| part!(f.system).firewall = Some(false));
    assert_eq!(x.id, "sec-firewall");
    let x = only(|f| part!(f.system).antivirus = Some(false));
    assert_eq!((x.id.as_str(), x.severity), ("sec-antivirus", Severity::Critical));
    let x = only(|f| part!(f.cpu).virtualization = Some(false));
    assert_eq!(x.id, "cpu-virt");
}

#[test]
fn bios_age_names_the_stick_and_bitlocker() {
    let old = |n: i64| {
        move |f: &mut Facts| {
            let b = part!(f.board);
            (b.bios_age_days, b.bios_date) = (Some(n), days_ago(n));
        }
    };
    assert_eq!(only(old(500)).severity, Severity::Optimization);
    let x = only(|f| {
        old(900)(f);
        let s = part!(f.storage);
        s.volumes[0].encryption = Some("BitLocker on".into());
        s.drives.push(Drive { index: 1, model: "SanDisk Cruzer".into(), bus: "USB".into(), media: "Flash".into(), removable: true, ..Default::default() });
        s.volumes.push(Volume { letter: "D:".into(), fs: Some("FAT32".into()), removable: true, drive: Some(1), size: 2 * GB, free: GB, ..Default::default() });
    });
    assert_eq!(x.severity, Severity::Warning);
    let text = serde_json::to_string(&x.guide).unwrap();
    assert!(text.contains("SanDisk Cruzer (D:)") && text.contains("Suspend BitLocker") && text.contains("M-FLASH"), "{text}");
    // A ready-made PC is looked up by its model and updated from Windows
    let x = only(|f| {
        old(900)(f);
        part!(f.board).vendor = Some("HP".into());
        part!(f.overview).model = Some("HP EliteDesk 800 G5".into());
    });
    let text = serde_json::to_string(&x.guide).unwrap();
    assert!(text.contains("BIOS of your HP EliteDesk 800 G5.") && text.contains("Open support.hp.com") && text.contains("Run the download") && !text.contains("stick"), "{text}");
}

#[test]
fn raptor_lake_voltage_fix() {
    let cpu = |name: &str, microcode: u32| {
        let mut f = healthy();
        f.cpu = Some(Cpu { name: name.into(), vendor: "Intel".into(), family: 6, model: 0xB7, microcode: Some(microcode), virtualization: Some(true), ..Default::default() });
        analyze(&f).findings
    };
    let x = cpu("Intel Core i7-13700K", 0x11D);
    assert_eq!((x.len(), x[0].id.as_str(), x[0].severity), (1, "cpu-microcode", Severity::Critical));
    assert!(cpu("Intel Core i7-13700K", 0x12B).is_empty());
    assert!(cpu("Intel Core i5-12400F", 0x34).is_empty());
}

#[test]
fn power_and_windows_settings() {
    let x = only(|f| (part!(f.power).plan_kind, part!(f.power).plan) = ("saver".into(), Some("Power saver".into())));
    assert_eq!(x.id, "pow-plan");
    let x = only(|f| part!(f.power).cpu_max = Some(80));
    assert_eq!(x.id, "pow-cpumax");
    let x = only(|f| part!(f.power).cpu_limit_percent = Some(62));
    assert_eq!(x.id, "cpu-throttle");
    let x = only(|f| part!(f.system).game_mode = Some(false));
    assert_eq!(x.id, "sys-gamemode");
    let x = only(|f| part!(f.system).reboot_pending = true);
    assert_eq!(x.id, "sys-reboot");
    let x = only(|f| part!(f.overview).uptime_s = 30 * 86400);
    assert_eq!(x.id, "sys-uptime");
    let x = only(|f| (part!(f.system).pagefile_auto, part!(f.system).pagefile_bytes) = (Some(false), None));
    assert_eq!(x.id, "sys-pagefile");
    let x = only(|f| part!(f.system).background_recording = Some(true));
    assert_eq!(x.id, "sys-recording");
    let x = only(|f| part!(f.system).startup = (0..16).map(|i| Startup { name: format!("App {i}"), enabled: true, ..Default::default() }).collect());
    assert_eq!((x.id.as_str(), x.level), ("sys-startup", Level::Medium));
    let x = only(|f| part!(f.overview).build = 19045);
    assert_eq!((x.id.as_str(), x.severity), ("os-support", Severity::Critical));
}

#[test]
fn laptop_on_battery_may_save_power() {
    let mut f = healthy();
    part!(f.overview).laptop = true;
    let p = part!(f.power);
    (p.on_ac, p.plan_kind) = (Some(false), "saver".into());
    p.battery = Some(Battery { health: Some(91), ..Default::default() });
    assert!(analyze(&f).findings.is_empty());
    part!(f.power).battery = Some(Battery { health: Some(55), cycles: Some(700), ..Default::default() });
    let a = analyze(&f);
    assert_eq!((a.findings.len(), a.findings[0].id.as_str()), (1, "bat-health"));
    assert!(a.findings[0].detected.contains("700"));
}

#[test]
fn missing_drivers_are_one_finding() {
    let dev = |name: &str, maker: Option<&str>, code: u32| Problem { name: name.into(), maker: maker.map(Into::into), id: format!(r"PCI\{name}"), code, meaning: "No driver".into() };
    let x = only(|f| part!(f.system).problem_devices = vec![dev("SM Bus Controller", Some("Intel"), 28), dev("RAID Controller", Some("Intel"), 28), dev("PCI Device", Some("Intel"), 28)]);
    assert!(x.title.starts_with("Intel chipset") && x.detected.starts_with("3 "), "{x:?}");
    assert!(x.guide.steps.iter().any(|s| s.body.contains("VMD")));
    let x = only(|f| part!(f.system).problem_devices = vec![dev("Webcam", None, 28)]);
    assert!(x.title.contains("1 device is without a driver"), "{}", x.title);
    // Turned off on purpose is not a fault
    let mut f = healthy();
    part!(f.system).problem_devices = vec![dev("Webcam", None, 22)];
    assert!(analyze(&f).findings.is_empty());
}

#[test]
fn dismissing_gives_points_back() {
    let mut f = healthy();
    part!(f.displays).list[0].hz = 60.0;
    let a = analyze(&f);
    assert_eq!(a.score(&[]), 90);
    assert_eq!(a.score(&[a.findings[0].id.clone()]), 100);
    assert_eq!((grade(100), grade(80), grade(60), grade(20)), ("Excellent", "Good", "Fair", "Needs attention"));
}

/// Problems on every part at once, to look at all the wording in one go.
fn broken() -> Facts {
    let mut f = healthy();
    part!(f.overview).build = 19045;
    part!(f.overview).uptime_s = 40 * 86400;
    let m = part!(f.memory);
    (m.speed, m.channels, m.used_percent) = (Some(4800), Some(1), 93);
    m.slots[1].capacity = Some(8 * GB);
    let g = &mut part!(f.gpu).list[0];
    (g.rebar, g.hags_enabled, g.driver_age_days) = (Some(false), Some(false), Some(500));
    g.link.as_mut().unwrap().width = Some(4);
    part!(f.displays).list[0].hz = 60.0;
    part!(f.displays).list[0].width = 1920;
    let d = &mut part!(f.storage).drives[0];
    (d.temp_c, d.trim, d.healthy, d.health) = (Some(85), Some(false), Some(false), Some("Unhealthy".into()));
    part!(f.storage).volumes[0].free = 10 * GB;
    part!(f.network).adapters[0].link_bps = Some(100_000_000);
    let b = part!(f.board);
    (b.secure_boot, b.tpm, b.bios_age_days) = (Some(false), Some(false), Some(1200));
    part!(f.cpu).virtualization = Some(false);
    let p = part!(f.power);
    (p.plan_kind, p.cpu_max) = ("saver".into(), Some(80));
    p.sensors = vec![Sensor { name: "NVIDIA GeForce RTX 4070".into(), source: "Graphics driver".into(), celsius: 89.0, ..Default::default() }];
    let s = part!(f.system);
    (s.game_mode, s.firewall, s.antivirus, s.reboot_pending, s.background_recording) = (Some(false), Some(false), Some(false), true, Some(true));
    (s.pagefile_auto, s.pagefile_bytes) = (Some(false), None);
    f
}

#[test]
fn every_finding_is_complete_and_actionable() {
    let a = analyze(&broken());
    assert!(a.findings.len() >= 22, "only {} findings", a.findings.len());
    assert!(a.score(&[]) == 0, "a PC this broken scores nothing");
    let mut seen = std::collections::HashSet::new();
    for x in &a.findings {
        assert!(seen.insert(x.id.clone()), "duplicate id {}", x.id);
        for (what, text) in [("title", &x.title), ("detected", &x.detected), ("target", &x.target), ("why", &x.why), ("impact", &x.impact), ("intro", &x.guide.intro), ("time", &x.guide.time)] {
            assert!(!text.trim().is_empty(), "{}: empty {what}", x.id);
            assert!(!text.contains("  ") && !text.contains("None") && !text.contains("Some("), "{}: {what} reads {text:?}", x.id);
        }
        for s in &x.guide.steps {
            assert!(!s.body.contains("  ") && !s.body.contains("your your") && s.body.ends_with(['.', '?']), "{}: step reads {:?}", x.id, s.body);
        }
        assert!(!x.actions.is_empty() || x.command.is_some() || !x.guide.steps.is_empty(), "{} offers nothing to do", x.id);
        for id in x.actions.iter().copied().chain(x.guide.steps.iter().filter_map(|s| s.action)) {
            assert!(crate::actions::find(id).is_some(), "{}: unknown action {id}", x.id);
        }
        if let Some(c) = x.command {
            assert!(read_only(c), "{}: {c}", x.id);
        }
    }
    // Most serious first
    assert!(a.findings.windows(2).all(|w| w[0].severity <= w[1].severity));
}

/// Commands offered for copying may only look, never change.
fn read_only(c: &str) -> bool {
    let bad = ["Set-", "Remove-", "New-", "Stop-", "Start-", "Restart-", "Disable-", "Enable-", "Clear-", "Invoke-", "Add-", "/setactive", "/change", "del ", "reg add", ">"];
    !bad.iter().any(|b| c.contains(b))
}
