use super::Shared;
use crate::facts::{Driver, Problem, Startup, System};
use crate::model::{Output, Raw, Row, Section, Status};
use crate::util::bytes;
use crate::win::gfx::Kernel;
use crate::win::pnp::{self, Device};
use crate::win::reg::{self, Key, Root};
use crate::win::{cpu, init_com, proc, wmi};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use windows::Win32::NetworkManagement::WindowsFirewall::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::core::PCWSTR;
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const TASKS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
const MEMORY: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management";
const SESSION_POWER: &str = r"SYSTEM\CurrentControlSet\Control\Session Manager\Power";

pub fn collect(shared: &Shared) -> Output<System> {
    let mut raw = Raw::default();
    // Two samples a moment apart give real processor use per program
    let (start, before) = (Instant::now(), proc::list());

    let devs = shared.devices();
    let drivers = drivers(devs);
    let startup = startup(&mut raw);
    let problems: Vec<Problem> = devs
        .iter()
        .filter_map(|d| {
            let code = d.problem.filter(|&c| c != 45)?;
            let maker = d.chip_maker();
            let vague = matches!(d.name.as_str(), "Unnamed device" | "PCI Device" | "Unknown device" | "Base System Device");
            // "ACPI\\INTC1056\\2&DABA3FF&0" -> "INTC1056"
            let short = d.id.split('\\').nth(1).unwrap_or("").split('&').take(2).collect::<Vec<_>>().join(" ");
            Some(Problem {
                name: if vague { format!("{}Unidentified device ({short})", maker.map(|m| format!("{m} ")).unwrap_or_default()).replacen(" Un", " un", maker.is_some() as usize) } else { d.name.clone() },
                maker: maker.map(str::to_string),
                id: d.id.clone(),
                code,
                meaning: pnp::problem_text(code).into(),
            })
        })
        .collect();
    raw.put("Key drivers", &drivers);
    raw.put("Devices with a problem code", devs.iter().filter(|d| d.problem.is_some()).collect::<Vec<_>>());

    let gamebar = Key::open(Root::User, r"Software\Microsoft\GameBar");
    let dvr = Key::open(Root::User, r"Software\Microsoft\Windows\CurrentVersion\GameDVR");
    let dx = reg::string(Root::User, r"Software\Microsoft\DirectX\UserGpuPreferences", "DirectXUserGlobalSettings");
    for (n, k) in [("GameBar", &gamebar), ("GameDVR", &dvr)] {
        raw.put(format!("Registry HKCU {n}"), k.as_ref().map(Key::json).unwrap_or(json!({ "unavailable": "Not present. Windows uses its defaults." })));
    }
    let num = |k: &Option<Key>, n: &str| k.as_ref().and_then(|k| k.get(n)).and_then(|v| v.u32());
    // Both missing means the switch was never touched, and Windows ships it on
    let game_mode = num(&gamebar, "AutoGameModeEnabled").or_else(|| num(&gamebar, "AllowAutoGameMode")).map(|v| v == 1).unwrap_or(true);
    let recording = num(&dvr, "HistoricalCaptureEnabled") == Some(1);
    let gpu = shared.adapters().iter().filter(|a| !a.software).max_by_key(|a| a.dedicated_video_memory);
    let hags = gpu.and_then(|a| Kernel::open(a.raw_luid)).and_then(|k| k.hags());

    let paging = reg::get(Root::Machine, MEMORY, "PagingFiles").map(|v| v.json());
    let auto = paging.as_ref().and_then(Value::as_array).map(|l| l.iter().any(|s| s.as_str().is_some_and(|s| s.starts_with('?'))));
    let files = wmi::fetch(&mut raw, r"root\cimv2", "SELECT * FROM Win32_PageFileUsage").unwrap_or_default();
    let mb = |k: &str| files.iter().filter_map(|f| f.u(k)).sum::<u64>() << 20;
    raw.put("Registry PagingFiles", &paging);

    let fast = reg::dword(Root::Machine, SESSION_POWER, "HiberbootEnabled").map(|v| v == 1);
    let wu = r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired";
    let cbs = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending";
    let (wu, cbs) = (reg::exists(Root::Machine, wu), reg::exists(Root::Machine, cbs));
    raw.put("Restart flags", json!({ "windows_update": wu, "component_servicing": cbs }));

    let av = wmi::fetch(&mut raw, r"root\SecurityCenter2", "SELECT * FROM AntiVirusProduct").unwrap_or_default();
    let other_fw = wmi::fetch(&mut raw, r"root\SecurityCenter2", "SELECT * FROM FirewallProduct").unwrap_or_default();
    // productState: 0x1000 in the middle byte is "on", a non-zero low byte is "out of date"
    let on = |o: &wmi::Obj| o.u("productState").is_some_and(|s| s & 0xF000 == 0x1000);
    let active = av.iter().find(|o| on(o));
    let fw = firewall();
    raw.put("Windows Firewall policy", json!(fw.iter().map(|(n, on, used)| json!({ "profile": n, "enabled": on, "in_use": used })).collect::<Vec<_>>()));
    let in_use: Vec<_> = fw.iter().filter(|p| p.2).collect();

    let mut perf = PERFORMANCE_INFORMATION { cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
    let counts = unsafe { K32GetPerformanceInfo(&mut perf, perf.cb).as_bool() };

    std::thread::sleep(Duration::from_millis(900).saturating_sub(start.elapsed()));
    let after = proc::list();
    let span = (start.elapsed().as_nanos() / 100) as u64;
    let all = proc::groups(&before, &after, span, cpu::times().len() as u32);
    raw.put("Running programs", { let mut a = all.clone(); a.sort_by(|x, y| y.ram.cmp(&x.ram)); a.iter().map(|p| json!({ "exe": p.exe, "processes": p.count, "cpu_percent": p.cpu, "private_bytes": p.ram })).collect::<Vec<_>>() });

    let f = System {
        game_mode: Some(game_mode),
        background_recording: Some(recording),
        fast_startup: fast,
        firewall: (!in_use.is_empty()).then(|| in_use.iter().all(|p| p.1)),
        firewall_other: other_fw.iter().find(|o| on(o)).and_then(|o| o.s("displayName")),
        antivirus: (!av.is_empty()).then_some(active.is_some()),
        processes: proc::top(all, 8),
        pagefile_auto: auto,
        pagefile_bytes: Some(mb("AllocatedBaseSize")).filter(|&b| b > 0),
        startup,
        reboot_pending: wu || cbs,
        problem_devices: problems,
        drivers,
    };

    let mut sections = vec![Section::new(
        "Key drivers",
        f.drivers
            .iter()
            .map(|d| {
                let day = d.date.as_deref().and_then(crate::util::Date::parse);
                let inbox = d.date.as_deref() == Some("2006-06-21"); // same fixed date for every built-in driver
                let v = match (&d.version, day) {
                    (Some(v), Some(day)) if !inbox => Some(format!("{v} · {}", day.pretty())),
                    (v, _) => v.clone(),
                };
                Row::new(&d.device, v).mono().note(format!(
                    "{} driver from {}{}",
                    d.role,
                    d.provider.as_deref().unwrap_or("an unknown provider"),
                    match (inbox, d.age_days) {
                        (true, _) => ". Windows deliberately dates its built-in drivers 21 June 2006, so the date says nothing about age.".to_string(),
                        (_, Some(a)) => format!(", {} old.", crate::util::age(a.max(1))),
                        _ => ".".into(),
                    }
                ))
            })
            .collect(),
    )];

    let dx_flag = |k: &str| dx.as_deref().and_then(|s| s.split(';').find_map(|p| p.strip_prefix(k)?.strip_prefix('='))).map(|v| v == "1");
    let default = |b: Option<bool>| match b {
        Some(true) => "On",
        Some(false) => "Off",
        None => "Never changed (Windows default)",
    };
    sections.push(Section::new(
        "Gaming",
        vec![
            Row::flag("Game Mode", f.game_mode, "On", "Off", true),
            Row::new("Hardware-accelerated GPU scheduling", hags.map(|h| match h {
                (_, true) => "On",
                (true, false) => "Off",
                _ => "Not supported by this graphics card",
            }))
            .status(if hags.is_some_and(|h| h.1) { Status::Ok } else { Status::Off })
            .hint("Read from the graphics kernel, so this is what is running now, not just the setting."),
            Row::new("Variable refresh rate", default(dx_flag("VRROptimizeEnable"))),
            Row::new("Optimizations for windowed games", default(dx_flag("SwapEffectUpgradeEnable"))),
            Row::new("Record gameplay in the background", if recording { "On" } else { "Off" }).note("Game Bar's background recording. It costs a little graphics performance while on."),
        ],
    ));

    sections.push(Section::new(
        "Startup & restarts",
        vec![
            Row::new("Programs that start with Windows", format!("{} on, {} off", f.startup.iter().filter(|s| s.enabled).count(), f.startup.iter().filter(|s| !s.enabled).count())),
            Row::new("Fast Startup", fast.map(|b| if b { "On" } else { "Off" })).hint("Shut down saves part of Windows to disk for a quicker start. Restart always does a full start."),
            Row::new("Restart waiting", if f.reboot_pending { "Yes, to finish installing updates" } else { "No" }).status(if f.reboot_pending { Status::Warn } else { Status::Ok }),
        ],
    ));

    sections.push(Section::new(
        "Virtual memory",
        vec![
            match (auto, f.pagefile_bytes) {
                (Some(false), None) => Row::new("Page file", "Turned off").status(Status::Warn),
                _ => Row::new("Page file", auto.map(|a| if a { "Managed by Windows" } else { "Set by hand" })).status(Status::Ok),
            },
            Row::new("Current size", f.pagefile_bytes.map(bytes)),
            Row::new("In use", f.pagefile_bytes.map(|_| bytes(mb("CurrentUsage")))),
            Row::new("Most used since start", f.pagefile_bytes.map(|_| bytes(mb("PeakUsage")))),
            Row::new("Location", Some(files.iter().filter_map(|o| o.s("Name")).collect::<Vec<_>>().join(", "))).mono(),
        ],
    ));

    let uac = reg::dword(Root::Machine, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", "EnableLUA").map(|v| v == 1);
    let sac = reg::dword(Root::Machine, r"SYSTEM\CurrentControlSet\Control\CI\Policy", "VerifiedAndReputablePolicyState");
    sections.push(Section::new(
        "Security",
        vec![
            Row::new("Antivirus", active.or(av.first()).and_then(|o| o.s("displayName")).map(|n| if active.is_some() { n } else { format!("{n} (off)") }))
                .status(if active.is_some() { Status::Ok } else { Status::Bad }),
            Row::new("Antivirus definitions", active.and_then(|o| o.u("productState")).map(|s| if s & 0xFF == 0 { "Up to date" } else { "Out of date" })),
            Row::new("Windows Firewall", f.firewall.map(|b| if b { "On" } else { "Off" }))
                .status(if f.firewall == Some(true) || f.firewall_other.is_some() { Status::Ok } else { Status::Warn })
                .hint(format!(
                    "{}{}",
                    fw.iter().map(|p| format!("{} networks: {}{}", p.0, if p.1 { "on" } else { "off" }, if p.2 { " (in use now)" } else { "" })).collect::<Vec<_>>().join(", "),
                    f.firewall_other.as_ref().map(|o| format!(". {o} is active instead.")).unwrap_or_else(|| ".".into())
                )),
            Row::flag("User Account Control", uac, "On", "Off", true),
            Row::new("Smart App Control", sac.map(|s| match s { 0 => "Off", 1 => "On", _ => "Evaluation mode" })),
        ],
    ));

    let mut trouble: Vec<Row> = f
        .problem_devices
        .iter()
        .map(|p| {
            Row::new(&p.name, format!("{} (code {})", p.meaning, p.code))
                .status(if p.code == 22 { Status::Off } else { Status::Warn })
                .note(format!("{}{}", p.maker.as_ref().map(|m| format!("{m} hardware · ")).unwrap_or_default(), p.id))
        })
        .collect();
    if trouble.is_empty() {
        trouble.push(Row::new("Devices with problems", "None").status(Status::Ok).note(format!("All {} connected devices report that they are working.", devs.len())));
    }
    sections.push(Section::new("Device problems", trouble));

    let mut by_ram = f.processes.clone();
    by_ram.sort_by(|a, b| b.ram.cmp(&a.ram));
    let mut rows: Vec<Row> = by_ram
        .iter()
        .map(|p| Row::new(&p.name, format!("{} · {}% CPU", bytes(p.ram), p.cpu)).note(if p.count > 1 { format!("{} · {} processes", p.exe, p.count) } else { p.exe.clone() }))
        .collect();
    if counts {
        rows.push(Row::new("Processes running", perf.ProcessCount));
        rows.push(Row::new("Threads", crate::util::commas(perf.ThreadCount as u64)));
        rows.push(Row::new("Handles", crate::util::commas(perf.HandleCount as u64)));
    }
    sections.push(Section::new("Heaviest programs", rows).note("Memory is what each program keeps for itself, the same number Task Manager shows."));

    sections.push(
        Section::new(
            "Startup programs",
            f.startup.iter().map(|s| Row::new(&s.name, if s.enabled { "On" } else { "Off" }).status(if s.enabled { Status::Ok } else { Status::Off }).note(s.source.clone())).collect(),
        )
        .sub(format!("{} entries", f.startup.len()))
        .folded(),
    );
    Output { sections, facts: f, raw }
}

/// The handful of drivers worth checking, by what they do.
fn drivers(devs: &[Device]) -> Vec<Driver> {
    let bus = |d: &Device| ["PCI\\", "USB\\", "HDAUDIO\\"].iter().any(|b| d.id.starts_with(b));
    let mut out: Vec<Driver> = vec![];
    let mut add = |role: &str, d: &Device| {
        if d.driver_version.is_some() && !out.iter().any(|o| o.device == d.name && o.version == d.driver_version) {
            let day = d.driver_day();
            out.push(Driver {
                role: role.into(),
                device: d.name.clone(),
                provider: d.driver_provider.clone(),
                version: d.driver_version.clone(),
                date: d.driver_date.clone(),
                age_days: day.map(|d| d.age_days()).filter(|_| d.driver_date.as_deref() != Some("2006-06-21")),
            });
        }
    };
    for (role, class) in [("Graphics", "Display"), ("Audio", "MEDIA"), ("Network", "Net"), ("Bluetooth", "Bluetooth")] {
        for d in devs.iter().filter(|d| d.class.eq_ignore_ascii_case(class) && bus(d)) {
            add(role, d);
        }
    }
    let chipset = ["smbus", "lpc", "espi", "management engine", "platform monitoring", "serial io", "psp", "gpio", "chipset", "sensor hub", "pci-to-isa", "amd-pci"];
    for d in devs.iter().filter(|d| d.class.eq_ignore_ascii_case("System") && d.id.starts_with("PCI\\")) {
        let n = d.name.to_ascii_lowercase();
        if chipset.iter().any(|c| n.contains(c)) {
            add("Chipset", d);
        }
    }
    for (role, class) in [("Storage controller", "SCSIAdapter"), ("Storage controller", "HDC"), ("USB controller", "USB")] {
        for d in devs.iter().filter(|d| d.class.eq_ignore_ascii_case(class) && d.id.starts_with("PCI\\")) {
            add(role, d);
        }
    }
    out
}

/// (profile, on, in use right now)
fn firewall() -> Vec<(&'static str, bool, bool)> {
    init_com();
    unsafe {
        let Ok(p) = CoCreateInstance::<_, INetFwPolicy2>(&NetFwPolicy2, None, CLSCTX_ALL) else { return vec![] };
        let now = p.CurrentProfileTypes().unwrap_or(0);
        [("Domain", NET_FW_PROFILE2_DOMAIN), ("Private", NET_FW_PROFILE2_PRIVATE), ("Public", NET_FW_PROFILE2_PUBLIC)]
            .into_iter()
            .filter_map(|(n, t)| Some((n, p.get_FirewallEnabled(t).ok()?.as_bool(), now & t.0 != 0)))
            .collect()
    }
}

/// Everything Task Manager's Startup page counts: Run keys, Startup folders and app tasks.
fn startup(raw: &mut Raw) -> Vec<Startup> {
    let mut out = vec![];
    // An odd first byte means the user switched the entry off
    let approved = |root: Root, list: &str, name: &str| {
        reg::get(root, &format!(r"{APPROVED}\{list}"), name).and_then(|v| v.bin().and_then(|b| b.first().copied())).is_none_or(|b| b % 2 == 0)
    };
    for (root, path, list, who) in [
        (Root::Machine, RUN, "Run", "all users"),
        (Root::Machine, RUN32, "Run32", "all users, 32-bit"),
        (Root::User, RUN, "Run", "this user"),
    ] {
        let Some(k) = Key::open(root, path) else { continue };
        raw.put(format!(r"Registry {} {path}", if matches!(root, Root::User) { "HKCU" } else { "HKLM" }), k.json());
        for (n, v) in k.values() {
            let Some(cmd) = v.str().filter(|c| !c.trim().is_empty()) else { continue };
            let exe = exe_of(cmd);
            let about = exe.as_deref().and_then(proc::describe).filter(|d| !d.eq_ignore_ascii_case(&n));
            out.push(Startup {
                name: about.clone().filter(|_| n.len() > 24 || n.contains('_')).unwrap_or_else(|| n.clone()),
                source: format!("Registry Run key for {who}{}", about.map(|a| format!(" · {a}")).unwrap_or_default()),
                enabled: approved(root, list, &n),
            });
        }
    }
    let folders = [
        (std::env::var("APPDATA"), Root::User, "this user"),
        (std::env::var("ProgramData"), Root::Machine, "all users"),
    ];
    for (base, root, who) in folders {
        let Ok(base) = base else { continue };
        let dir = format!(r"{base}\Microsoft\Windows\Start Menu\Programs\{}", if who == "all users" { "StartUp" } else { "Startup" });
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            if file.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            out.push(Startup {
                name: file.rsplit_once('.').map(|p| p.0.to_string()).unwrap_or_else(|| file.clone()),
                source: format!("Startup folder for {who}"),
                enabled: approved(root, "StartupFolder", &file),
            });
        }
    }
    let mut tasks = vec![];
    if let Some(k) = Key::open(Root::User, TASKS) {
        for pkg in k.subkeys() {
            let Some(p) = Key::open(Root::User, &format!(r"{TASKS}\{pkg}")) else { continue };
            for t in p.subkeys() {
                let Some(state) = reg::dword(Root::User, &format!(r"{TASKS}\{pkg}\{t}"), "State") else { continue };
                tasks.push(json!({ "package": pkg, "task": t, "state": state }));
                out.push(Startup { name: store_name(&pkg).unwrap_or_else(|| package_name(&pkg)), source: "Startup task of a Store app".into(), enabled: matches!(state, 2 | 4) });
            }
        }
    }
    raw.put("App startup tasks", tasks);
    out.sort_by_key(|s| (!s.enabled, s.name.to_lowercase()));
    out
}

/// The name a Store app shows in the Start menu.
fn store_name(family: &str) -> Option<String> {
    let base = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let (name, publisher) = family.rsplit_once('_')?;
    let full = Key::open(Root::User, base)?.subkeys().into_iter().find(|k| k.starts_with(&format!("{name}_")) && k.ends_with(&format!("_{publisher}")))?;
    let s = reg::string(Root::User, &format!(r"{base}\{full}"), "DisplayName")?;
    // Some packages store a bare resource key that only means something next to the package name
    let s = match s.strip_prefix("ms-resource:") {
        Some(key) if key.starts_with('/') => format!("@{{{full}?{s}}}"),
        Some(key) => format!("@{{{full}?ms-resource://{name}/Resources/{key}}}"),
        None => s,
    };
    if !s.starts_with('@') {
        return Some(s);
    }
    let mut b = [0u16; 256];
    unsafe { SHLoadIndirectString(PCWSTR(crate::util::wide(&s).as_ptr()), &mut b, None).ok()? };
    Some(crate::util::utf16z(&b)).filter(|s| !s.is_empty() && !s.starts_with("ms-resource"))
}

/// "Microsoft.WindowsTerminal_8wekyb3d8bbwe" -> "Windows Terminal"
fn package_name(p: &str) -> String {
    let n = p.split('_').next().unwrap_or(p);
    let n = n.split_once('.').map_or(n, |x| x.1).replace(['.', '-'], " ");
    let mut out = String::new();
    let mut last = ' ';
    for c in n.chars() {
        if c.is_uppercase() && last.is_lowercase() {
            out.push(' ');
        }
        out.push(c);
        last = c;
    }
    out
}

/// Program path from a startup command, with %VARIABLES% filled in.
fn exe_of(cmd: &str) -> Option<String> {
    let c = cmd.trim();
    let path = match c.strip_prefix('"') {
        Some(r) => r.split('"').next()?.to_string(),
        None => {
            let end = c.to_ascii_lowercase().find(".exe")? + 4;
            c[..end].to_string()
        }
    };
    let mut out = String::new();
    let mut parts = path.split('%');
    out.push_str(parts.next()?);
    let mut inside = true;
    for p in parts {
        if inside {
            out.push_str(&std::env::var(p).unwrap_or_default());
        } else {
            out.push_str(p);
        }
        inside = !inside;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_commands() {
        assert_eq!(exe_of(r#""C:\A B\x.exe" -silent"#).as_deref(), Some(r"C:\A B\x.exe"));
        assert_eq!(exe_of(r"C:\Program Files\No-IP Client\noip-agent.exe ").as_deref(), Some(r"C:\Program Files\No-IP Client\noip-agent.exe"));
        std::env::set_var("CORE_TEST_DIR", r"C:\T");
        assert_eq!(exe_of(r"%CORE_TEST_DIR%\y.exe /a").as_deref(), Some(r"C:\T\y.exe"));
        assert_eq!(exe_of("rundll32"), None);
    }

    #[test]
    fn package_names() {
        assert_eq!(package_name("Microsoft.WindowsTerminal_8wekyb3d8bbwe"), "Windows Terminal");
        assert_eq!(package_name("MSTeams_8wekyb3d8bbwe"), "MSTeams");
        assert_eq!(package_name("OpenAI.ChatGPT-Desktop_2p2nqsd0c76g0"), "Chat GPT Desktop");
    }
}
