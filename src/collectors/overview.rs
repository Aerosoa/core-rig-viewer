use super::Shared;
use crate::facts::Overview;
use crate::model::{Output, Raw, Row, Section, Sens, Status};
use crate::util::{duration, local_time, now_unix, Date};
use crate::win::reg::{self, Root};
use crate::win::{is_admin, smbios, wmi};
use windows::core::GUID;
use windows::Win32::System::SystemInformation::GetTickCount64;

const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

pub fn collect(_: &Shared) -> Output<Overview> {
    let mut raw = Raw::default();
    let os = wmi::fetch(&mut raw, r"root\cimv2", "SELECT * FROM Win32_OperatingSystem").unwrap_or_default();
    let cs = wmi::fetch(&mut raw, r"root\cimv2", "SELECT * FROM Win32_ComputerSystem").unwrap_or_default();
    if let Some(k) = reg::Key::open(Root::Machine, NT) {
        raw.put(format!(r"Registry HKLM\{NT}"), k.json());
    }
    raw.put("SMBIOS type 1 (System)", smbios::table().raw(1));
    raw.put("SMBIOS type 3 (Chassis)", smbios::table().raw(3));
    let (os, cs) = (os.first(), cs.first());
    let nt = |n: &str| reg::string(Root::Machine, NT, n);

    let build = nt("CurrentBuild").and_then(|b| b.parse().ok()).unwrap_or(0u32);
    let build_full = match reg::dword(Root::Machine, NT, "UBR") {
        Some(u) => format!("{build}.{u}"),
        None => build.to_string(),
    };
    let sys = smbios::table().first(1);
    let chassis = smbios::table().first(3).and_then(|r| r.u8(5)).map(|b| b & 127);
    let form = chassis.and_then(|c| {
        Some(match c {
            3 => "Desktop",
            4 => "Low-profile desktop",
            5 => "Pizza box",
            6 => "Mini tower",
            7 => "Tower",
            8..=10 | 14 => "Laptop",
            11 => "Handheld",
            13 => "All-in-one",
            15 => "Space-saving desktop",
            30 => "Tablet",
            31 => "Convertible laptop",
            32 => "Detachable laptop",
            35 => "Mini PC",
            36 => "Stick PC",
            _ => return None,
        })
    });
    let laptop = matches!(chassis, Some(8..=10 | 14 | 30..=32)) || cs.and_then(|c| c.u("PCSystemType")) == Some(2);
    let uptime_s = unsafe { GetTickCount64() } / 1000;
    let f = Overview {
        os_name: os
            .and_then(|o| o.s("Caption"))
            .map(|s| s.replace("Microsoft ", ""))
            .or_else(|| nt("ProductName"))
            .unwrap_or_else(|| "Windows".into()),
        os_version: nt("DisplayVersion"),
        build,
        build_full,
        arch: os.and_then(|o| o.s("OSArchitecture")).unwrap_or_else(|| std::env::consts::ARCH.into()),
        hostname: cs.and_then(|c| c.s("DNSHostName")).or_else(|| cs.and_then(|c| c.s("Name"))).unwrap_or_default(),
        maker: sys.and_then(|s| s.text(4)),
        model: sys.and_then(|s| s.text(5)),
        laptop,
        form_factor: form.map(str::to_string),
        uptime_s,
        admin: is_admin(),
    };

    let installed = reg::dword(Root::Machine, NT, "InstallDate").map(|t| Date::from_unix(t as i64).with_age());
    let user = std::env::var("USERNAME").ok();
    let domain = cs.and_then(|c| {
        let d = c.s("Domain").or_else(|| c.s("Workgroup"))?;
        Some(if c.b("PartOfDomain") == Some(true) { format!("{d} (domain)") } else { format!("{d} (workgroup)") })
    });
    let boot = now_unix() - uptime_s as i64;
    let sections = vec![
        Section::new(
            "Windows",
            vec![
                Row::new("Edition", &f.os_name),
                Row::new("Version", &f.os_version),
                Row::new("OS build", &f.build_full).mono(),
                Row::new("Kernel", os.and_then(|o| o.s("Version")).map(|v| format!("NT {v}"))).mono(),
                Row::new("Architecture", &f.arch),
                Row::new("Installed", installed),
                activation(),
                Row::new("System language", os.and_then(|o| o.strs("MUILanguages").first().cloned())),
                Row::new("Time zone", timezone()),
            ],
        ),
        Section::new(
            "This session",
            vec![
                Row::new("Uptime", duration(uptime_s)).live("uptime"),
                Row::new("Last started", local_time(boot))
                    .note("With Fast Startup on, Shut down does not reset this. Restart does."),
                Row::new("CORE is running as", if f.admin { "Administrator" } else { "Standard user" })
                    .status(if f.admin { Status::Ok } else { Status::Off })
                    .note(if f.admin {
                        "Every sensor Windows offers is unlocked."
                    } else {
                        "Enough for almost everything. A few readings need administrator rights and are marked."
                    }),
            ],
        ),
        Section::new(
            "Identity",
            vec![
                Row::new("Device name", &f.hostname).sens(Sens::Host),
                Row::new("Signed-in user", user).sens(Sens::User),
                Row::new("Network membership", domain),
                Row::new("System maker", &f.maker),
                Row::new("System model", &f.model)
                    .missing("The motherboard maker left this field at its factory filler text, which is normal for a custom-built PC."),
                Row::new("Form factor", &f.form_factor),
                Row::new("System serial number", sys.and_then(|s| s.text(7)))
                    .sens(Sens::Serial)
                    .missing("Not filled in by the maker. Normal for a custom-built PC."),
                Row::new("Windows product ID", nt("ProductId")).sens(Sens::Id).mono(),
                Row::new("Machine GUID", reg::string(Root::Machine, r"SOFTWARE\Microsoft\Cryptography", "MachineGuid"))
                    .sens(Sens::Id)
                    .mono(),
            ],
        )
        .note("Private values are removed from everything you copy or export while Privacy Shield is on."),
    ];
    Output { sections, facts: f, raw }
}

/// License state as Windows itself judges it. The product key is never read.
fn activation() -> Row {
    type F = unsafe extern "system" fn(*const GUID, *mut i32, *mut u8) -> i32;
    let windows = GUID::from_u128(0x55c92734_d682_4d71_983e_d6ec3f16059f);
    let mut state = -1;
    let ok = unsafe {
        crate::win::dynamic::<F>("slwga.dll", "SLIsGenuineLocal").is_some_and(|f| f(&windows, &mut state, std::ptr::null_mut()) == 0)
    };
    let r = Row::new(
        "Activation",
        ok.then_some(match state {
            0 => "Activated",
            1 => "Not activated",
            2 => "License files were modified",
            _ => "Could not be checked offline",
        }),
    );
    if state == 0 { r.status(Status::Ok) } else { r.status(Status::Warn) }
}

fn timezone() -> Option<String> {
    let k = r"SYSTEM\CurrentControlSet\Control\TimeZoneInformation";
    let name = reg::string(Root::Machine, k, "TimeZoneKeyName")?;
    let m = crate::util::local_offset() / 60;
    Some(format!("{name} (UTC{}{:02}:{:02})", if m < 0 { '-' } else { '+' }, m.abs() / 60, m.abs() % 60))
}
