use super::*;
use crate::facts::Memory;
use crate::util::bytes;

pub const RULES: [Rule; 5] = [speed, channels, mixed, pressure, capacity];
const GB: u64 = 1 << 30;
const LIST: &str = "Get-CimInstance Win32_PhysicalMemory | Format-Table DeviceLocator, Capacity, Speed, ConfiguredClockSpeed, PartNumber";

fn speed(f: &Facts) -> Vec<Verdict> {
    let (Some(m), Some(b), Some(_)) = (&f.memory, &f.board, &f.cpu) else { return vec![] };
    let id = "mem-speed";
    let Some(now) = m.speed else {
        return unknown(id, "memory", "Memory speed", "The BIOS does not report how fast the memory is running.");
    };
    let Some(rated) = m.rated else {
        return unknown(id, "memory", "Memory profile (XMP / EXPO)", format!("Running at {now} MT/s. The part number does not say what speed the kit is sold for, so CORE cannot compare."));
    };
    if now + 50 >= rated {
        return pass(id, "memory", "Memory runs at its rated speed", format!("{now} MT/s"));
    }
    if b.mem_oc == Some(false) {
        return pass(
            id,
            "memory",
            "Memory runs as fast as this board allows",
            format!("{now} MT/s. The kit is sold for {rated}, but {} boards cannot run memory above the processor's official speed.", b.chipset.as_deref().unwrap_or("these")),
        );
    }
    let bios = bios::of(f);
    find(id, Severity::Warning, "memory", "Memory is running below its rated speed")
        .values(format!("{now} MT/s"), format!("{rated} MT/s with {} on", bios.profile))
        .why(format!("Memory starts at a safe default speed until its {} profile is switched on in the BIOS. You paid for {rated} MT/s and are using {:.0}% of it.", bios.profile, now as f64 / rated as f64 * 100.0))
        .impact(Level::Medium, "Around 5 to 15% higher frame rates in games that are limited by the processor, and smoother lows.")
        .open(&["recovery", "memtest"])
        .command(LIST)
        .guide(
            "About 5 minutes",
            format!("This is one switch in the BIOS of your {}.", bios.name),
            vec![
                bios.enter(),
                step("Turn the profile on", format!("Go to {} and choose {}, profile 1.{}", bios.memory, bios.profile, if bios.profile == "EXPO" { " If your kit only offers XMP, choose that." } else { "" })),
                bios.save("The first start can take a minute while the board tests the new speed."),
                step_open("If it does not start", "Wait two minutes. The board usually falls back by itself. If not, clear the BIOS settings as the manual describes and pick a lower speed.", "memtest"),
            ],
        )
        .caution("Memory profiles are technically overclocking. They are safe on supported kits, but turn the profile off again if you see crashes.")
        .done()
}

fn channels(f: &Facts) -> Vec<Verdict> {
    let Some(m) = &f.memory else { return vec![] };
    let id = "mem-channels";
    let free = m.slots.len() as u32 - m.slots_used.min(m.slots.len() as u32);
    match m.channels {
        Some(n) if n >= 2 => pass(id, "memory", format!("Memory runs in {} channel", if n == 2 { "dual" } else { "multi" }), format!("{} modules sharing {n} channels", m.slots_used)),
        None if m.slots_used == 0 => vec![],
        None => unknown(id, "memory", "Memory channels", "The BIOS names its slots in a way that does not reveal their channel."),
        Some(_) if m.slots_used >= 2 => find(id, Severity::Warning, "memory", "Both memory modules share one channel")
            .values("Single channel", "Dual channel")
            .why("Your modules sit in slots of the same channel, so the processor can only talk to one at a time. That halves memory bandwidth.")
            .impact(Level::High, "Often 10 to 30% in games, and far more with integrated graphics. It costs nothing to fix.")
            .command(LIST)
            .guide(
                "About 10 minutes",
                "Move one module to the other channel.",
                vec![
                    step("Shut down fully", "Shut down, switch off the power supply, and hold the power button for five seconds."),
                    step("Move one module", "On boards with four slots, use the 2nd and 4th slot counted from the processor. The manual calls them A2 and B2."),
                    step("Start and check", "Press firmly until both clips click. Start Windows, open CORE and press Re-scan."),
                ],
            )
            .done(),
        Some(_) => {
            let size = m.slots.iter().find(|s| s.filled).and_then(|s| s.capacity).map(bytes).unwrap_or_default();
            let kind = m.ddr.clone().unwrap_or_default();
            let mut v = find(id, if free > 0 { Severity::Warning } else { Severity::Upgrade }, "memory", "Memory runs in single channel")
                .values(format!("1 module of {size}"), "2 matching modules")
                .why("With one module the processor has half the memory bandwidth it was designed for.")
                .impact(Level::High, "Often 10 to 30% in games, and far more with integrated graphics.")
                .command(LIST);
            v = if free > 0 {
                v.guide(
                    "About 10 minutes once you have the module",
                    format!("You have {free} free slot{}. Add a second module like the one installed.", if free == 1 { "" } else { "s" }),
                    vec![
                        step("Buy a match", format!("Get another {size} {kind} module, ideally the same part number{}.", m.slots.iter().find_map(|s| s.part.as_ref()).map(|p| format!(" ({p})")).unwrap_or_default())),
                        step("Fit it", "Shut down, switch off the power supply, and press the module in until the clips click. With four slots, use the 2nd and 4th from the processor."),
                        step("Check", "Start Windows, open CORE and press Re-scan. It should say Dual channel."),
                    ],
                )
            } else {
                v.guide("Not a quick fix", "This PC has a single memory slot, so it cannot run in dual channel.", vec![])
            };
            v.done()
        }
    }
}

fn mixed(f: &Facts) -> Vec<Verdict> {
    let Some(m) = &f.memory else { return vec![] };
    let s: Vec<_> = m.slots.iter().filter(|s| s.filled).collect();
    if s.len() < 2 {
        return vec![];
    }
    let differ = |g: &dyn Fn(&&crate::facts::Slot) -> String| s.iter().any(|x| g(x) != g(&s[0]));
    let size = differ(&|x| format!("{:?}", x.capacity));
    let speed = differ(&|x| format!("{:?}", x.jedec.or(x.rated)));
    let part = differ(&|x| format!("{:?}", x.part));
    let list = join(&s.iter().map(|x| format!("{} {}", x.capacity.map(bytes).unwrap_or_default(), x.part.clone().unwrap_or_else(|| x.maker.clone().unwrap_or_default()))).collect::<Vec<_>>());
    if !size && !speed {
        let d = if part { format!("Same size and speed, different part numbers: {list}") } else { format!("{} identical modules", s.len()) };
        return pass("mem-mixed", "memory", "Memory modules match", d);
    }
    find("mem-mixed", Severity::Optimization, "memory", "Memory modules do not match")
        .values(list, "A matched kit")
        .why(if size {
            "With different sizes, only part of your memory runs in dual channel. The rest runs at half the bandwidth."
        } else {
            "All modules run at the speed and timings of the slowest one."
        })
        .impact(Level::Low, "A few percent in games, plus fewer stability problems with memory profiles on.")
        .command(LIST)
        .guide(
            "Only worth it at your next upgrade",
            "Mixed memory works. There is no setting to change.",
            vec![
                step("Leave it if it is stable", "If the PC does not crash, you lose very little."),
                step("When you upgrade, buy one kit", "Modules sold together in one box are tested together. Do not add a third or fourth odd module."),
            ],
        )
        .done()
}

fn heaviest(f: &Facts) -> String {
    let mut p: Vec<_> = f.system.iter().flat_map(|s| s.processes.iter()).filter(|p| p.exe != "Memory Compression" && p.exe != "System" && p.exe != "svchost.exe").collect();
    p.sort_by(|a, b| b.ram.cmp(&a.ram));
    join(&p.iter().take(4).map(|p| format!("{} ({})", p.name, bytes(p.ram))).collect::<Vec<_>>())
}

fn pressure(f: &Facts) -> Vec<Verdict> {
    let (Some(m), Some(_)) = (&f.memory, &f.system) else { return vec![] };
    let id = "mem-pressure";
    if m.used_percent < 80 {
        return pass(id, "memory", "Enough free memory right now", format!("{}% of {} in use", m.used_percent, bytes(m.usable)));
    }
    let top = heaviest(f);
    find(id, Severity::Warning, "memory", format!("Memory is {}% full right now", m.used_percent))
        .values(format!("{}% of {} in use", m.used_percent, bytes(m.usable)), "Below 80% with your usual programs open")
        .why(format!("When memory fills up, Windows parks data on the drive, which is many times slower. Games then stutter and programs pause.{}", if top.is_empty() { String::new() } else { format!(" The biggest users are {top}.") }))
        .impact(if m.used_percent >= 90 { Level::High } else { Level::Medium }, "Fewer stutters and faster switching between programs.")
        .open(&["taskmgr", "startup"])
        .command("Get-Process | Group-Object Name | ForEach-Object { [pscustomobject]@{ Program = $_.Name; MB = [int](($_.Group | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB) } } | Sort-Object MB -Descending | Select-Object -First 10")
        .guide(
            "About 5 minutes",
            format!("Free memory now, then stop it filling up again.{}", if top.is_empty() { String::new() } else { format!(" Biggest right now: {top}.") }),
            vec![
                step_open("Close what you are not using", "In Task Manager, click the Memory column to sort. Close the big programs you do not need from their own window or tray icon.", "taskmgr"),
                step_open("Stop programs from starting by themselves", "Turn off everything you do not need the moment Windows starts. You can still open it by hand.", "startup"),
                step("Watch the browser", "Every tab uses memory. Turn on the browser's memory saver and remove extensions you do not use."),
                step("Still full?", "Then the PC needs more memory. See the upgrade advice in this list."),
            ],
        )
        .done()
}

fn capacity(f: &Facts) -> Vec<Verdict> {
    let (Some(m), Some(g), Some(_)) = (&f.memory, &f.gpu, &f.board) else { return vec![] };
    let gb = (m.installed as f64 / GB as f64).round() as u64;
    let card = g.list.iter().find(|g| g.kind == "discrete" && g.vram >= 6 * GB);
    let goal = if gb < 16 { 16 } else { 32 };
    if gb == 0 {
        return vec![];
    }
    if gb >= 32 || (gb >= 16 && card.is_none()) {
        return pass("mem-capacity", "memory", "Plenty of memory installed", format!("{gb} GB"));
    }
    let free = m.slots.len() as u32 - m.slots_used.min(m.slots.len() as u32);
    // Adding the missing second module is already the advice for single channel
    if m.channels == Some(1) && m.slots_used == 1 && free > 0 && gb * 2 >= goal {
        return vec![];
    }
    let kind = kit_kind(m, f);
    let have = layout(m);
    let title = match card {
        Some(c) if gb >= 16 => format!("{gb} GB of memory holds back your {}", c.name.replace("NVIDIA GeForce ", "").replace("AMD Radeon ", "")),
        _ => format!("{gb} GB of memory is not much today"),
    };
    let how = match (free, m.slots.len()) {
        (0, 0) => "Check the manual for the memory type before buying.".to_string(),
        (0, n) => format!("{} slots are in use, so a new kit replaces the current one.", if n == 2 { "Both".into() } else { format!("All {n}") }),
        (n, _) => format!("You have {n} free slot{}, so you can add a matching pair instead of replacing.", if n == 1 { "" } else { "s" }),
    };
    let max = m.max_capacity.filter(|&c| c >= m.installed).map(|c| format!(" This board takes up to {}.", bytes(c))).unwrap_or_default();
    find("mem-capacity", Severity::Upgrade, "memory", title)
        .values(have, format!("{goal} GB ({kind})"))
        .why(format!("Many new games ask for {goal} GB once a browser, voice chat and a launcher run next to them. With less, Windows leans on the page file and frame times get uneven. {how}{max}"))
        .impact(if m.used_percent >= 80 || gb < 16 { Level::High } else { Level::Medium }, "Smoother games and multitasking. One of the best value upgrades for this PC.")
        .command(LIST)
        .guide(
            "About 15 minutes once you have the kit",
            how.clone(),
            vec![
                step("Buy the right kit", format!("Look for {goal} GB as 2 × {} GB, {kind}. Anything faster works too, but will run at the speed your board and processor allow.", goal / 2)),
                step("Swap the modules", "Shut down, switch off the power supply, and hold the power button for five seconds. Open the clips, lift the old modules out, and press the new ones in until they click."),
                step("Check", "Start Windows, open CORE and press Re-scan. The Memory page should show both new modules and Dual channel."),
            ],
        )
        .done()
}

/// "2 × 8 GB, 2 of 2 slots used"
fn layout(m: &Memory) -> String {
    let caps: Vec<u64> = m.slots.iter().filter_map(|s| s.capacity).collect();
    let same = caps.iter().all(|c| Some(c) == caps.first());
    let mods = match caps.first() {
        Some(c) if same => format!("{} × {}", caps.len(), bytes(*c)),
        _ => join(&caps.iter().map(|c| bytes(*c)).collect::<Vec<_>>()),
    };
    format!("{} ({mods}), {} of {} slots used", bytes(m.installed), m.slots_used, m.slots.len())
}

/// "DDR4-3200", limited to what the board can run.
fn kit_kind(m: &Memory, f: &Facts) -> String {
    let ddr = m.ddr.clone().unwrap_or_else(|| "same type as now".into());
    let locked = f.board.as_ref().and_then(|b| b.mem_oc) == Some(false);
    let speed = if locked { m.speed } else { m.rated.or(m.speed) };
    let form = m.slots.iter().find_map(|s| s.form.as_deref()).filter(|f| *f == "SO-DIMM").map(|_| " SO-DIMM").unwrap_or("");
    match speed {
        Some(s) => format!("{ddr}-{s}{form}"),
        None => format!("{ddr}{form}"),
    }
}
