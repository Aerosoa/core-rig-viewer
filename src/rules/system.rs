use super::*;
use crate::facts::Problem;
use crate::util::{duration, now_unix, Date};

pub const RULES: [Rule; 13] =
    [plan, processor_limit, throttled, game_mode, startup, drivers_missing, devices, reboot, uptime, page_file, recording, support, small_things];

fn plan(f: &Facts) -> Vec<Verdict> {
    let (Some(p), Some(o)) = (&f.power, &f.overview) else { return vec![] };
    let name = p.plan.clone().unwrap_or_else(|| "Unknown".into());
    let eco = p.plan_kind == "saver" || (p.plan_kind == "balanced" && p.mode.as_deref() == Some("Best power efficiency"));
    if !eco || (o.laptop && p.on_ac == Some(false)) {
        let extra = match p.plan_kind.as_str() {
            "balanced" => format!("{name}. On current processors it performs the same as High performance and uses less power when idle."),
            _ => name,
        };
        return pass("pow-plan", "power", "Power plan does not hold the PC back", extra);
    }
    find("pow-plan", Severity::Warning, "power", "Windows is saving power instead of running fast")
        .values(if p.plan_kind == "saver" { name } else { "Best power efficiency".into() }, "Balanced")
        .why("This setting keeps the processor at low speed to save electricity. That makes sense on battery, not on a plugged-in PC.")
        .impact(Level::High, "Higher and steadier frame rates, and quicker reactions everywhere.")
        .open(&["power", "power-plans"])
        .command("powercfg /getactivescheme")
        .guide(
            "About 1 minute",
            "Pick a power mode that lets the processor speed up.",
            vec![
                step_open("Change the plan", "In Power Options choose Balanced.", "power-plans"),
                step_open("Change the power mode", "Under Power mode choose Balanced or Best performance.", "power"),
            ],
        )
        .done()
}

fn processor_limit(f: &Facts) -> Vec<Verdict> {
    let Some(p) = &f.power else { return vec![] };
    let Some(max) = p.cpu_max else { return vec![] };
    if max >= 100 {
        return pass("pow-cpumax", "power", "Processor may use its full speed", "Maximum processor state is 100%");
    }
    find("pow-cpumax", Severity::Warning, "power", format!("The power plan limits your processor to {max}%"))
        .values(format!("{max}%"), "100%")
        .why("Anything below 100% also switches off turbo boost on most processors, so the loss is much bigger than the number suggests.")
        .impact(Level::High, "Brings turbo boost back.")
        .open(&["power-plans"])
        .command("powercfg /query SCHEME_CURRENT SUB_PROCESSOR PROCTHROTTLEMAX")
        .guide(
            "About 2 minutes",
            "Raise the limit in the advanced plan settings.",
            vec![
                step_open("Open Power Options", "Next to the active plan choose Change plan settings, then Change advanced power settings.", "power-plans"),
                step("Raise the limit", "Open Processor power management > Maximum processor state and set it to 100%."),
            ],
        )
        .done()
}

fn throttled(f: &Facts) -> Vec<Verdict> {
    let Some(p) = &f.power else { return vec![] };
    match p.cpu_limit_percent {
        None => unknown("cpu-throttle", "power", "Processor slowdown", "Windows does not report it on this PC."),
        // A capped plan shows up here too and has its own advice
        Some(l) if l >= 95 || p.cpu_max.is_some_and(|m| m < 100) => pass("cpu-throttle", "power", "Processor is not being slowed down", "No heat or power limit is active"),
        Some(l) => find("cpu-throttle", Severity::Warning, "power", format!("Your processor is being held at {l}%"))
            .values(format!("Limited to {l}%"), "No limit")
            .why("The firmware or Windows is slowing the processor down right now. Heat is the usual reason. On laptops it can also be a weak charger.")
            .impact(Level::High, "Full speed under load, and less noise.")
            .open(&["taskmgr", "resmon"])
            .guide(
                "About 20 minutes",
                "Check heat first.",
                vec![
                    step("Check the temperature", "CORE cannot read processor temperature, because Windows has no driver for it. HWiNFO shows it. Above 95 °C under load is too hot."),
                    step("Clean the cooler", "Blow the dust out of the heatsink and fans. If the cooler is older than about five years, renew the thermal paste."),
                    step("Laptop?", "Use the original charger and a hard, flat surface."),
                ],
            )
            .done(),
    }
}

fn game_mode(f: &Facts) -> Vec<Verdict> {
    let (Some(s), Some(g)) = (&f.system, &f.gpu) else { return vec![] };
    match s.game_mode {
        Some(true) => pass("sys-gamemode", "system", "Game Mode is on", "Windows puts games first"),
        None => vec![],
        Some(false) if g.list.is_empty() => vec![],
        Some(false) => find("sys-gamemode", Severity::Optimization, "system", "Game Mode is off")
            .values("Off", "On")
            .why("Game Mode gives the game you are playing priority over background work, and holds back Windows Update while you play.")
            .impact(Level::Low, "Steadier frame rates when other programs are busy. Little change on an idle PC.")
            .open(&["game-mode"])
            .command("Get-ItemProperty HKCU:\\Software\\Microsoft\\GameBar | Format-List AutoGameModeEnabled, AllowAutoGameMode")
            .guide(
                "About 1 minute",
                "It is a single switch.",
                vec![
                    step_open("Open Game Mode", "Switch Game Mode on.", "game-mode"),
                    step("If a game gets worse", "A few games run better without it, mostly when you stream or record. If that happens, turn it off again and dismiss this advice."),
                ],
            )
            .done(),
    }
}

fn startup(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.system else { return vec![] };
    let on: Vec<_> = s.startup.iter().filter(|x| x.enabled).collect();
    if on.len() <= 8 {
        return pass("sys-startup", "system", "Few programs start with Windows", format!("{} of {} entries are on", on.len(), s.startup.len()));
    }
    // Drivers, security and anti-cheat should stay, so only name what is safe to turn off
    let keep = ["securityhealth", "vanguard", "realtek", "nvidia", "amd", "intel", "defender"];
    let names: Vec<String> = on.iter().map(|x| x.name.clone()).filter(|n| !keep.iter().any(|k| n.to_lowercase().contains(k))).collect();
    let shown = names.iter().take(6).cloned().collect::<Vec<_>>();
    let anticheat = on.iter().find(|x| x.name.to_lowercase().contains("vanguard"));
    find("sys-startup", Severity::Optimization, "system", format!("{} programs start with Windows", on.len()))
        .values(format!("{} on", on.len()), "8 or fewer")
        .why(format!("Each one makes the first minutes after signing in slower and keeps using memory afterwards. Among them: {}.", join(&shown)))
        .impact(if on.len() >= 15 { Level::Medium } else { Level::Low }, "Faster sign-in and more free memory all day.")
        .open(&["startup", "taskmgr"])
        .command("Get-CimInstance Win32_StartupCommand | Format-Table Name, Location")
        .guide(
            "About 3 minutes",
            "Turning a program off here does not uninstall it. You can still open it whenever you want.",
            vec![
                step_open("Open Startup apps", "Sort by Startup impact to see the heavy ones first.", "startup"),
                step("Turn off what you do not need right away", format!("Good candidates: {}.", join(&names))),
                step("Leave these on", format!("Windows Security, audio and graphics driver helpers{}.", if anticheat.is_some() { ", and Riot Vanguard if you play Valorant or League of Legends" } else { "" })),
                step("Check", "Restart when it suits you, then press Re-scan."),
            ],
        )
        .done()
}

fn names(l: &[&Problem]) -> String {
    let mut n: Vec<String> = l.iter().map(|p| p.name.clone()).collect();
    n.dedup();
    if n.len() > 4 {
        let more = n.len() - 3;
        n.truncate(3);
        n.push(format!("{more} more"));
    }
    join(&n)
}

fn drivers_missing(f: &Facts) -> Vec<Verdict> {
    let (Some(s), Some(_), Some(_)) = (&f.system, &f.board, &f.cpu) else { return vec![] };
    let l: Vec<&Problem> = s.problem_devices.iter().filter(|p| p.code == 28).collect();
    if l.is_empty() {
        return pass("sys-drivers", "system", "Every device has a driver", "Nothing is waiting for one in Device Manager");
    }
    let o = bios::of(f);
    let chip = l.iter().filter(|p| matches!(p.maker.as_deref(), Some("Intel" | "AMD"))).count();
    let maker = l.iter().find_map(|p| p.maker.clone()).unwrap_or_default();
    let mostly_chipset = chip * 2 > l.len();
    let raid = l.iter().any(|p| p.name.contains("RAID"));
    let title = if mostly_chipset { format!("{} chipset drivers are missing", maker) } else { format!("{} device{} without a driver", l.len(), if l.len() == 1 { " is" } else { "s are" }) };
    let mut steps = vec![
        step_open("Try Windows Update first", "Look under Optional updates > Driver updates and install what is offered.", "update-optional"),
        step(
            "Then get them from the board maker",
            if mostly_chipset {
                format!("Open {} in your browser, search for {}, and download the newest Chipset driver and, if it is listed, Serial IO.", o.site, o.board)
            } else {
                format!("Open {} in your browser, search for {}, and download the drivers for: {}.", o.site, o.board, names(&l))
            },
        ),
        step("Install and restart", "Run the installer and restart when it asks."),
    ];
    if raid && maker == "Intel" {
        steps.push(step("The RAID Controller entry", "It belongs to Intel Rapid Storage (VMD). You only need that driver if you use RAID. If you do not, you can ignore this one, or turn VMD off in the BIOS."));
    }
    steps.push(step_open("Check", "Device Manager should show no yellow marks. Then press Re-scan here.", "devices"));
    find("sys-drivers", Severity::Warning, "system", title)
        .values(format!("{} without a driver: {}", l.len(), names(&l)), "A driver for every device")
        .why(if mostly_chipset {
            format!("Windows runs without them, but parts of the motherboard stay idle. {} chipset drivers handle sensors, power saving and communication between parts, and some monitoring and lighting programs depend on them.", maker)
        } else {
            "A device without a driver does not work, even if it is plugged in correctly.".to_string()
        })
        .impact(if mostly_chipset { Level::Low } else { Level::Medium }, if mostly_chipset { "Better power management and working board tools. Not a speed boost." } else { "Makes the device usable." })
        .open(&["devices", "update-optional"])
        .command("Get-PnpDevice -PresentOnly | Where-Object Status -ne 'OK' | Format-Table Status, Class, FriendlyName, InstanceId -AutoSize")
        .guide("About 10 minutes", format!("Install the drivers made for your {}.", o.name), steps)
        .done()
}

fn devices(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.system else { return vec![] };
    let l: Vec<&Problem> = s.problem_devices.iter().filter(|p| !matches!(p.code, 28 | 22)).collect();
    if l.is_empty() {
        return pass("sys-devices", "system", "No device reports an error", "Checked every connected device");
    }
    let virt = l.iter().all(|p| p.name.contains("Hyper-V") || p.id.starts_with(r"ROOT\"));
    find("sys-devices", if virt { Severity::Optimization } else { Severity::Warning }, "system", if l.len() == 1 { format!("{} is not working", l[0].name) } else { format!("{} devices are not working", l.len()) })
        .values(join(&l.iter().map(|p| format!("{}: {} (code {})", p.name, p.meaning.to_lowercase(), p.code)).collect::<Vec<_>>()), "Working")
        .why(if virt { "This is a software device, not a part in your PC. If you use WSL, Docker or Hyper-V, their networking may be affected. Otherwise nothing you use depends on it." } else { "Windows found the device but could not get it going." })
        .impact(if virt { Level::Low } else { Level::Medium }, if virt { "Only matters if you use virtual machines or WSL." } else { "Makes the device usable again." })
        .open(&["devices"])
        .command("Get-PnpDevice -PresentOnly | Where-Object Status -ne 'OK' | Format-Table Status, Class, FriendlyName, InstanceId -AutoSize")
        .guide(
            "About 5 minutes",
            "Work through these in order and stop when it is fixed.",
            vec![
                step("Restart once", "Choose Restart, not Shut down. With Fast Startup on, Shut down does not reload drivers."),
                step_open("Reinstall it", "Find it in Device Manager, right-click it, choose Uninstall device, then use Action > Scan for hardware changes.", "devices"),
                if virt {
                    step_open("Not using Hyper-V?", "Under Optional features > More Windows features you can see whether Hyper-V and Virtual Machine Platform are on. Leave them on if you use WSL, Docker or memory integrity.", "optional-features")
                } else {
                    step("Update its driver", "Get the newest driver from the maker's website.")
                },
            ],
        )
        .done()
}

fn reboot(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.system else { return vec![] };
    if !s.reboot_pending {
        return pass("sys-reboot", "system", "No restart is waiting", "All installed updates are active");
    }
    find("sys-reboot", Severity::Optimization, "system", "Windows is waiting for a restart")
        .values("Restart pending", "Restarted")
        .why("Updates are downloaded but not active until you restart. That includes security fixes.")
        .impact(Level::Medium, "Finishes your updates.")
        .open(&["update"])
        .guide("About 5 minutes", "Save your work and choose Restart, not Shut down.", vec![step_open("Restart from Windows Update", "Choose Restart now, or schedule it for tonight.", "update")])
        .done()
}

fn uptime(f: &Facts) -> Vec<Verdict> {
    let (Some(o), Some(s)) = (&f.overview, &f.system) else { return vec![] };
    let days = o.uptime_s / 86400;
    if days < 14 {
        return pass("sys-uptime", "system", "Windows was restarted recently", duration(o.uptime_s));
    }
    let fast = s.fast_startup == Some(true);
    find("sys-uptime", Severity::Optimization, "system", format!("Windows has not restarted for {days} days"))
        .values(duration(o.uptime_s), "A restart every week or two")
        .why(format!("Programs slowly leak memory and small faults add up.{}", if fast { " Fast Startup is on, so Shut down does not clear this. Only Restart does." } else { "" }))
        .impact(Level::Low, "Fixes odd slowdowns and frees memory.")
        .command("(Get-Date) - (Get-CimInstance Win32_OperatingSystem).LastBootUpTime")
        .guide("About 2 minutes", "Save your work, then Start > Power > Restart.", vec![])
        .done()
}

fn page_file(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.system else { return vec![] };
    if s.pagefile_auto.is_none() {
        return unknown("sys-pagefile", "system", "Page file", "Windows did not report its page file settings.");
    }
    if s.pagefile_bytes.is_some() || s.pagefile_auto == Some(true) {
        return pass("sys-pagefile", "system", "Page file is available", if s.pagefile_auto == Some(true) { "Managed by Windows" } else { "Size set by hand" });
    }
    find("sys-pagefile", Severity::Warning, "system", "The page file is turned off")
        .values("No page file", "Managed by Windows")
        .why("Without it, programs crash the moment memory is reserved in full, even when a lot of it is not in use. Some games refuse to start.")
        .impact(Level::Medium, "Prevents sudden crashes in big games.")
        .open(&["virtual-memory"])
        .command("Get-CimInstance Win32_PageFileUsage | Format-Table Name, AllocatedBaseSize, CurrentUsage")
        .guide(
            "About 2 minutes",
            "Hand it back to Windows.",
            vec![
                step_open("Open Performance Options", "Go to Advanced > Virtual memory > Change.", "virtual-memory"),
                step("Let Windows manage it", "Tick Automatically manage paging file size for all drives, choose OK and restart."),
            ],
        )
        .done()
}

fn recording(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.system else { return vec![] };
    if s.background_recording != Some(true) {
        return vec![];
    }
    find("sys-recording", Severity::Optimization, "system", "Windows records your games in the background")
        .values("On", "Off, unless you use it")
        .why("Game Bar keeps recording so you can save the last moments of a game. That takes a share of the graphics card all the time.")
        .impact(Level::Low, "A few percent more performance in games.")
        .open(&["captures"])
        .command("Get-ItemProperty HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\GameDVR | Select-Object HistoricalCaptureEnabled  # 1 = on, 0 or empty = off")
        .guide("About 1 minute", "Turn it off if you do not use it.", vec![step_open("Open Captures", "Switch off Record what happened.", "captures")])
        .done()
}

/// End of support for Home and Pro editions.
fn end_of_support(build: u32) -> Option<(&'static str, Date)> {
    let d = |y, m, d| Date { y, m, d };
    Some(match build {
        ..=19045 => ("Windows 10", d(2025, 10, 14)),
        22000 => ("Windows 11 21H2", d(2023, 10, 10)),
        22621 => ("Windows 11 22H2", d(2024, 10, 8)),
        22631 => ("Windows 11 23H2", d(2025, 11, 11)),
        26100 => ("Windows 11 24H2", d(2026, 10, 13)),
        26200 => ("Windows 11 25H2", d(2027, 10, 12)),
        _ => return None,
    })
}

fn support(f: &Facts) -> Vec<Verdict> {
    let Some(o) = &f.overview else { return vec![] };
    let long = ["Enterprise", "Education", "LTSC", "Server"].iter().any(|e| o.os_name.contains(e));
    let version = format!("{} {}", o.os_name, o.os_version.as_deref().unwrap_or(""));
    let Some((name, end)) = end_of_support(o.build).filter(|_| !long) else {
        return pass("os-support", "overview", "This Windows version gets updates", format!("{} (build {})", version.trim(), o.build_full));
    };
    if end.age_days() < 0 {
        return pass("os-support", "overview", "This Windows version gets updates", format!("{name}, until {}", end.pretty()));
    }
    find("os-support", Severity::Critical, "overview", format!("{name} no longer gets security updates"))
        .values(format!("{name}, support ended {}", end.pretty()), "A supported Windows 11 version")
        .why("New security holes in this version are found every month and are no longer fixed.")
        .impact(Level::High, "Keeps your PC protected.")
        .open(&["update"])
        .command("Get-ComputerInfo -Property OsName, OsVersion, WindowsVersion")
        .guide(
            "About an hour, mostly waiting",
            "Move to a version that still gets updates. Your files and programs stay.",
            vec![
                step("Back up important files", "Upgrades rarely go wrong, but a copy costs nothing."),
                step_open("Check for the upgrade", "Windows Update offers the newest version if your PC meets the requirements.", "update"),
                step("Not offered?", "Check TPM and Secure Boot on the Motherboard page. Those two are the usual reason."),
            ],
        )
        .done()
}

/// Findings about parts most PCs do not have or that rarely apply.
fn small_things(f: &Facts) -> Vec<Verdict> {
    let mut out = vec![];
    if let Some(p) = f.peripherals.as_ref().filter(|p| !p.slow_usb.is_empty()) {
        out.extend(
            find("usb-slow", Severity::Optimization, "peripherals", "A USB 3 device is running at USB 2 speed")
                .values(join(&p.slow_usb), "USB 3 speed (5 Gbps or more)")
                .why("The device supports USB 3 but is connected through a USB 2 port, hub or cable.")
                .impact(Level::Medium, "Up to ten times faster copies on drives and docks.")
                .open(&["devices"])
                .guide(
                    "About 1 minute",
                    "Change the port, then the cable.",
                    vec![
                        step("Use a USB 3 port", "Look for a blue or red socket, or the letters SS. The ones on the back of the PC are the most reliable."),
                        step("Try another cable", "Many charging cables only carry USB 2."),
                        step("Check", "Press Re-scan here."),
                    ],
                )
                .done(),
        );
    }
    if let Some((h, b)) = f.power.as_ref().and_then(|p| p.battery.as_ref()).and_then(|b| Some((b.health?, b))) {
        let worn = h < 60;
        out.extend(if h >= 80 {
            pass("bat-health", "power", "Battery is in good shape", format!("{h}% of its original capacity"))
        } else {
            find("bat-health", if worn { Severity::Warning } else { Severity::Optimization }, "power", format!("Battery holds {h}% of its original charge"))
                .values(format!("{h}%{}", b.cycles.map(|c| format!(" after {c} charge cycles")).unwrap_or_default()), "Above 80%")
                .why("Batteries wear out with age and heat. A worn one gives less time away from the charger and can make the PC slow down.")
                .impact(if worn { Level::High } else { Level::Low }, "Longer time on battery.")
                .open(&["power"])
                .command("Get-CimInstance -Namespace root/WMI -ClassName BatteryFullChargedCapacity | Format-Table InstanceName, FullChargedCapacity")
                .guide(
                    "Depends on the laptop",
                    "Slow the wear now, replace it when it bothers you.",
                    vec![
                        step("Limit charging", "If the maker's app offers a charge limit of 80%, turn it on while you mostly work plugged in."),
                        step("Replace it", "Use an original battery or a repair shop. Stop using the laptop if the case or touchpad bulges."),
                    ],
                )
                .done()
        });
    }
    if out.is_empty() && f.overview.is_some() && now_unix() < 1_700_000_000 {
        // A clock this wrong breaks secure websites and every age shown here
        out.extend(
            find("os-clock", Severity::Warning, "overview", "The clock of this PC is wrong")
                .values(Date::from_unix(now_unix()).pretty(), "Today's date")
                .why("Ages in CORE and secure websites depend on the right date. If it resets after unplugging, the small battery on the motherboard is empty.")
                .impact(Level::Medium, "Fixes certificate errors and wrong ages.")
                .open(&["about"])
                .guide("About 10 minutes", "Set the date in Settings > Time & language. If it comes back wrong, replace the CR2032 battery on the motherboard.", vec![])
                .done(),
        );
    }
    out
}
