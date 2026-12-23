use super::*;
use crate::util::{age, Date};

pub const RULES: [Rule; 9] = [firewall, antivirus, bios_age, microcode, boot_mode, secure_boot, certificates, tpm, virtualization];

fn firewall(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.system else { return vec![] };
    if let Some(o) = &s.firewall_other {
        return pass("sec-firewall", "system", "A firewall is active", o.clone());
    }
    match s.firewall {
        Some(true) => pass("sec-firewall", "system", "Windows Firewall is on", "Active for the network you are using"),
        None => unknown("sec-firewall", "system", "Windows Firewall", "Windows did not report its firewall state."),
        Some(false) => find("sec-firewall", Severity::Warning, "system", "Windows Firewall is turned off")
            .values("Off for the network in use", "On")
            .why("The firewall blocks other devices from reaching programs on your PC. With it off, anything on your network, such as a guest's infected phone, can try every open port. Your router only protects you from the outside.")
            .impact(Level::High, "Closes off your PC from other devices without slowing anything down.")
            .open(&["firewall"])
            .command("Get-NetFirewallProfile | Format-Table Name, Enabled")
            .guide(
                "About 2 minutes",
                "Turn it back on. Games and voice chat keep working.",
                vec![
                    step_open("Open Firewall & network protection", "The network marked (active) is the one that matters most.", "firewall"),
                    step("Turn on each network type", "Click Domain, Private and Public in turn and switch Microsoft Defender Firewall on."),
                    step("Hosting a game server?", "Do not switch the whole firewall off for it. Choose Allow an app through firewall and tick only the server program."),
                    step("Check", "Press Re-scan here."),
                ],
            )
            .done(),
    }
}

fn antivirus(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.system else { return vec![] };
    match s.antivirus {
        Some(true) => pass("sec-antivirus", "system", "Antivirus is on", "Real-time protection reports as active"),
        None => unknown("sec-antivirus", "system", "Antivirus", "Windows Security Center did not answer."),
        Some(false) => find("sec-antivirus", Severity::Critical, "system", "No antivirus is running")
            .values("Off", "On")
            .why("Nothing is checking the files you download and run.")
            .impact(Level::High, "Protects your accounts, files and games from theft.")
            .open(&["antivirus"])
            .command("Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct | Format-Table displayName, productState")
            .guide(
                "About 2 minutes",
                "Turn on the protection built into Windows.",
                vec![
                    step_open("Open Virus & threat protection", "Under settings, choose Manage settings.", "antivirus"),
                    step("Turn on Real-time protection", "If it switches itself off again, run a full scan. Some malware does this."),
                ],
            )
            .done(),
    }
}

fn bios_age(f: &Facts) -> Vec<Verdict> {
    let (Some(b), Some(_), Some(_)) = (&f.board, &f.cpu, &f.storage) else { return vec![] };
    let id = "bios-age";
    let version = b.bios_version.clone().unwrap_or_default();
    let Some(days) = b.bios_age_days else {
        return unknown(id, "board", "BIOS age", "The BIOS does not carry a release date.");
    };
    let day = b.bios_date.as_deref().and_then(Date::parse).map(|d| d.pretty()).unwrap_or_default();
    if days < 365 {
        return pass(id, "board", "BIOS is recent", format!("{version} from {day}"));
    }
    let o = bios::of(f);
    let old = days > 2 * 365;
    let mut steps = vec![
        step("Find the newest BIOS", format!("Open {} in your browser, search for {}, and open its BIOS downloads. You have version {version} from {day}. If the newest one is the same, you are done.", o.site, o.board)),
        step("Read what it fixes", "Security or stability fixes are worth it. If the list only adds support for processors you do not own, you can skip it."),
    ];
    steps.extend(o.install(f));
    steps.push(step("Set your options again", format!("An update resets the BIOS. Turn your memory profile, fan curve and boot order back on if you had changed them. Then press Re-scan here.")));
    find(id, if old { Severity::Warning } else { Severity::Optimization }, "board", format!("BIOS is {} old", age(days)))
        .values(format!("{version} from {day}"), "The newest version for your board")
        .why(format!("{} publishes BIOS updates that fix security holes, crashes and memory problems. {}", o.brand, if o.ready_made { "Windows Update does not always bring them." } else { "Windows Update does not install them on custom-built PCs." }))
        .impact(Level::Low, "Security and stability. Do not expect more speed.")
        .open(&["msinfo", "recovery"])
        .command("Get-CimInstance Win32_BIOS | Format-List Manufacturer, SMBIOSBIOSVersion, ReleaseDate")
        .guide("About 20 minutes", format!("Update the BIOS of your {}.", o.name), steps)
        .caution("Do not switch the PC off during the update. If your area has power cuts, wait for a calm moment.")
        .done()
}

/// Intel 13th and 14th generation desktop chips can damage themselves on old microcode.
fn microcode(f: &Facts) -> Vec<Verdict> {
    let (Some(c), Some(_)) = (&f.cpu, &f.board) else { return vec![] };
    let raptor = c.vendor == "Intel" && c.family == 6 && matches!(c.model, 0xB7 | 0xBF);
    let gen = ["i5-13", "i7-13", "i9-13", "i5-14", "i7-14", "i9-14"].iter().any(|g| c.name.contains(g));
    if !raptor || !gen {
        return vec![];
    }
    let Some(m) = c.microcode else {
        return unknown("cpu-microcode", "cpu", "Processor voltage fix", "Windows does not report the microcode version.");
    };
    if m >= 0x12B {
        return pass("cpu-microcode", "cpu", "Processor has the voltage fix", format!("Microcode 0x{m:X}"));
    }
    let o = bios::of(f);
    let mut steps = vec![step("Get the newest BIOS", format!("Open {} in your browser and search for {}. The notes should mention microcode 0x12B or newer.", o.site, o.board))];
    steps.extend(o.install(f));
    if !o.ready_made {
        steps.push(step("Use Intel's own limits", "After the update, load the default settings and choose the Intel Default Settings power profile."));
    }
    find("cpu-microcode", Severity::Critical, "cpu", "Your processor is missing Intel's voltage fix")
        .values(format!("Microcode 0x{m:X}"), "0x12B or newer")
        .why(format!("Intel found that 13th and 14th generation desktop processors can ask for too much voltage and slowly damage themselves. The {} is one of them. The fix only comes with a BIOS update.", c.name))
        .impact(Level::High, "Prevents permanent damage that shows up as crashes in games.")
        .open(&["msinfo", "recovery"])
        .command("Get-ItemProperty 'HKLM:\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0' | Format-List ProcessorNameString, 'Update Revision'")
        .guide(
            "About 20 minutes",
            format!("Update the BIOS of your {}.", o.name),
            steps,
        )
        .caution("If games already crash, the damage may be done. Intel extended the warranty on these processors, so ask for a replacement.")
        .done()
}

fn boot_mode(f: &Facts) -> Vec<Verdict> {
    let (Some(b), Some(_)) = (&f.board, &f.cpu) else { return vec![] };
    match b.uefi {
        Some(true) => pass("sec-uefi", "board", "Windows starts in UEFI mode", "Not in legacy / CSM mode"),
        None => unknown("sec-uefi", "board", "Boot mode", "Windows did not report it."),
        Some(false) => {
            let o = bios::of(f);
            find("sec-uefi", Severity::Warning, "board", "Windows starts in legacy mode")
                .values("Legacy / CSM", "UEFI")
                .why("Legacy mode is a compatibility layer from the 1980s. Secure Boot, Resizable BAR and some anti-cheat systems need UEFI.")
                .impact(Level::Medium, "Unlocks Secure Boot and Resizable BAR, and starts faster.")
                .open(&["disks", "msinfo"])
                .command("$env:firmware_type")
                .guide(
                    "About 20 minutes",
                    "The drive has to be converted before the BIOS setting is changed. In the other order, Windows will not start.",
                    vec![
                        step("Back up first", "Copy important files to another drive."),
                        step("Convert the drive", "Windows includes a tool for this. Open Terminal as administrator and run: mbr2gpt /validate /allowFullOS. If it reports success, run: mbr2gpt /convert /allowFullOS."),
                        o.enter(),
                        step("Turn off CSM", format!("Go to {}.", o.csm)),
                        o.save(""),
                    ],
                )
                .caution("Do not turn CSM off until the conversion has reported success.")
                .done()
        }
    }
}

fn secure_boot(f: &Facts) -> Vec<Verdict> {
    let (Some(b), Some(_)) = (&f.board, &f.cpu) else { return vec![] };
    if b.uefi == Some(false) {
        return vec![]; // covered by the boot mode advice
    }
    match b.secure_boot {
        Some(true) => pass("sec-secureboot", "board", "Secure Boot is on", "Only signed software can start before Windows"),
        None => unknown("sec-secureboot", "board", "Secure Boot", "The BIOS did not report it."),
        Some(false) => {
            let o = bios::of(f);
            find("sec-secureboot", Severity::Warning, "board", "Secure Boot is off")
                .values("Off", "On")
                .why("Secure Boot stops malware from loading before Windows does, where no antivirus can see it. Valorant, Battlefield, Call of Duty and other games require it on Windows 11.")
                .impact(Level::Medium, "Better protection, and games with strict anti-cheat will start.")
                .open(&["recovery", "msinfo"])
                .command("Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\SecureBoot\\State' | Format-List UEFISecureBootEnabled")
                .guide(
                    "About 5 minutes",
                    format!("This is a setting in the BIOS of your {}.", o.name),
                    vec![o.enter(), step("Turn it on", format!("Go to {}. If it asks, install the default keys.", o.secure_boot)), o.save("")],
                )
                .done()
        }
    }
}

fn certificates(f: &Facts) -> Vec<Verdict> {
    let Some(b) = &f.board else { return vec![] };
    if b.secure_boot != Some(true) {
        return vec![];
    }
    match b.secure_boot_certs.as_deref() {
        Some("Updated") => pass("sec-certs", "board", "Secure Boot certificates are current", "The 2023 certificates are installed"),
        None => unknown("sec-certs", "board", "Secure Boot certificates", "This Windows version does not report whether the 2023 certificates are installed."),
        Some(s) => {
            let o = bios::of(f);
            find("sec-certs", Severity::Warning, "board", "Secure Boot needs its new certificates")
                .values(if s == "InProgress" { "Update in progress" } else { "Not installed" }, "2023 certificates installed")
                .why("The certificates Secure Boot has used since 2011 expired during 2026. Without the new ones, your PC keeps starting but stops getting protection against new boot malware.")
                .impact(Level::Low, "Keeps Secure Boot up to date.")
                .open(&["update", "msinfo"])
                .command("Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\SecureBoot\\Servicing' | Format-List UEFICA2023Status")
                .guide(
                    "About 10 minutes",
                    "Windows installs them by itself once everything else is up to date.",
                    vec![
                        step_open("Install all updates", "Install everything, restart, and check again until nothing is left.", "update"),
                        step("Give it a few days", "Microsoft rolls this out in steps. Restart now and then."),
                        step("Still missing?", format!("Update the BIOS from {}. Some boards need it before they accept the new certificates.", o.site)),
                    ],
                )
                .done()
        }
    }
}

fn tpm(f: &Facts) -> Vec<Verdict> {
    let (Some(b), Some(_)) = (&f.board, &f.cpu) else { return vec![] };
    let two = b.tpm_version.as_deref().is_some_and(|v| v.starts_with('2'));
    match b.tpm {
        Some(true) if two => pass("sec-tpm", "board", "TPM 2.0 is on", "Required by Windows 11"),
        None => unknown("sec-tpm", "board", "TPM", "Windows did not report a TPM state."),
        s => {
            let o = bios::of(f);
            find("sec-tpm", Severity::Warning, "board", if s == Some(true) { "TPM is an old version" } else { "TPM is off or missing" })
                .values(b.tpm_version.as_ref().filter(|_| s == Some(true)).map(|v| format!("TPM {v}")).unwrap_or_else(|| "Not found".into()), "TPM 2.0")
                .why("The TPM keeps your encryption keys and PIN safe. Windows 11 and some anti-cheat systems need version 2.0. Every processor since about 2018 has one built in, but many boards ship with it switched off.")
                .impact(Level::Medium, "Windows 11 support, device encryption and Windows Hello.")
                .open(&["tpm", "device-security"])
                .command("tpmtool getdeviceinformation")
                .guide(
                    "About 5 minutes",
                    format!("Turn on the TPM inside your processor, in the BIOS of your {}.", o.name),
                    vec![o.enter(), step("Turn it on", format!("Go to {}.", o.tpm)), o.save("")],
                )
                .done()
        }
    }
}

fn virtualization(f: &Facts) -> Vec<Verdict> {
    let (Some(c), Some(_)) = (&f.cpu, &f.board) else { return vec![] };
    match c.virtualization {
        Some(true) => pass("cpu-virt", "cpu", "Processor virtualization is on", "Used by memory integrity, WSL and emulators"),
        None => unknown("cpu-virt", "cpu", "Processor virtualization", "Windows did not report it."),
        Some(false) => {
            let o = bios::of(f);
            find("cpu-virt", Severity::Optimization, "cpu", "Processor virtualization is off")
                .values("Off in the BIOS", "On")
                .why("Android emulators, WSL, virtual machines and Windows' memory integrity all need it.")
                .impact(Level::Low, "Needed only for those programs. It does not slow down anything else.")
                .open(&["recovery", "taskmgr"])
                .command("(Get-CimInstance Win32_ComputerSystem).HypervisorPresent -or (Get-CimInstance Win32_Processor).VirtualizationFirmwareEnabled  # True = on")
                .guide(
                    "About 5 minutes",
                    format!("This is a setting in the BIOS of your {}.", o.name),
                    vec![o.enter(), step("Turn it on", format!("Go to {}.", o.virtualization)), o.save("")],
                )
                .done()
        }
    }
}
