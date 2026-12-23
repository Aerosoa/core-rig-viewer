use super::*;
use crate::collectors::gpu::link_text;
use crate::facts::Gpu;
use crate::util::{age, bytes, Date};

pub const RULES: [Rule; 5] = [link, rebar, driver, hags, temperature];
const SMI: &str = "nvidia-smi --query-gpu=name,driver_version,pcie.link.gen.current,pcie.link.width.current,temperature.gpu --format=csv";
const CIM: &str = "Get-CimInstance Win32_VideoController | Format-List Name, DriverVersion, DriverDate";

fn cards(f: &Facts) -> impl Iterator<Item = &Gpu> {
    f.gpu.iter().flat_map(|g| g.list.iter()).filter(|g| g.kind == "discrete")
}

fn short(g: &Gpu) -> String {
    g.name.replace("NVIDIA GeForce ", "").replace("NVIDIA ", "").replace("AMD Radeon ", "").replace("Intel(R) ", "")
}

fn cmd(g: &Gpu) -> &'static str {
    if g.vendor == "NVIDIA" { SMI } else { CIM }
}

fn link(f: &Facts) -> Vec<Verdict> {
    let Some(b) = &f.board else { return vec![] };
    let mut out = vec![];
    for g in cards(f) {
        let id = format!("gpu-link:{}", g.name);
        let Some(l) = g.link.as_ref().filter(|l| l.width.is_some()) else {
            out.extend(unknown(id, "gpu", "Graphics card slot speed", "The graphics driver does not report its PCI Express link."));
            continue;
        };
        let width = l.width.unwrap_or(0);
        let full = [l.wired_width, l.max_width].into_iter().flatten().min().unwrap_or(width);
        let now = link_text(l.gen, l.width).unwrap_or_default();
        let gen = [l.max_gen, l.slot_gen].into_iter().flatten().min();
        if width >= full {
            // Eight lanes on an old slot is a real cost that no setting can fix
            if let (Some(s @ ..=3), Some(m @ 4..), true) = (l.slot_gen, l.max_gen, full <= 8) {
                out.extend(
                    find(id, Severity::Upgrade, "gpu", format!("{} is limited by an older slot", short(g)))
                        .values(format!("PCIe {s}.0 x{width}"), format!("PCIe {m}.0 x{width}"))
                        .why(format!("The {} only has {full} lanes, so it relies on a fast slot. The slot in your {} is one or more generations older, which cuts the connection in half or more.", short(g), b.product.as_deref().unwrap_or("motherboard")))
                        .impact(Level::Low, "A few percent on average. More in games that run out of video memory.")
                        .command(cmd(g))
                        .guide("Nothing to do today", "No setting changes this. Keep it in mind when you next replace the motherboard and processor.", vec![])
                        .done(),
                );
                continue;
            }
            let why = match l.wired_width.filter(|w| Some(*w) < l.max_width) {
                Some(w) => format!("{} on a PCIe {}.0 slot. This card is built with {w} lanes, so x{w} is its full width.", if let Some(g) = gen { format!("Up to PCIe {g}.0 x{width}") } else { now }, l.slot_gen.unwrap_or(gen.unwrap_or(4))),
                None => format!("x{width}, the full width of the card"),
            };
            out.extend(pass(id, "gpu", "Graphics card uses all its lanes", why));
            continue;
        }
        out.extend(
            find(id, Severity::Warning, "gpu", format!("{} is running with fewer lanes than it has", short(g)))
                .values(format!("x{width}"), format!("x{full}"))
                .why("The connection between the graphics card and the processor is narrower than it should be. The usual reasons are the wrong slot, a card that is not fully seated, a riser cable, or an SSD that shares lanes with the slot.")
                .impact(if width * 4 <= full { Level::High } else { Level::Medium }, "From a few percent at half width to a large loss at x4 or below.")
                .open(&["devices"])
                .command(cmd(g))
                .guide(
                    "About 15 minutes",
                    format!("Check how the card sits in your {}.", b.product.as_deref().unwrap_or("motherboard")),
                    vec![
                        step("Use the top slot", "The long slot closest to the processor has the most lanes. Lower long slots often only have four."),
                        step("Reseat the card", "Shut down, switch off the power supply, release the slot clip, take the card out and press it back in until the clip clicks."),
                        step("Check shared lanes", "On some boards an M.2 SSD takes lanes from the graphics slot. The manual says which M.2 socket does this."),
                        step("Check", "Start Windows, open CORE and press Re-scan."),
                    ],
                )
                .done(),
        );
    }
    out
}

fn supports_rebar(g: &Gpu) -> bool {
    let n = g.name.to_ascii_uppercase();
    let series = |p: &str, list: &[char]| n.split(p).nth(1).and_then(|r| r.trim_start().chars().next()).is_some_and(|c| list.contains(&c));
    (n.contains("RTX") && series("RTX", &['3', '4', '5']) && !n.contains("QUADRO")) || (n.contains("RX ") && series("RX", &['6', '7', '9'])) || n.contains("ARC")
}

fn rebar(f: &Facts) -> Vec<Verdict> {
    if f.board.is_none() || f.cpu.is_none() {
        return vec![];
    }
    let mut out = vec![];
    for g in cards(f) {
        let id = format!("gpu-rebar:{}", g.name);
        out.extend(match g.rebar {
            Some(true) => pass(id, "gpu", "Resizable BAR is on", format!("The processor can reach all {} of video memory", g.bar_bytes.map(bytes).unwrap_or_default())),
            Some(false) if supports_rebar(g) => {
                let b = bios::of(f);
                let arc = g.vendor == "Intel";
                find(id, Severity::Warning, "gpu", "Resizable BAR is off")
                    .values(format!("{} window", g.bar_bytes.map(bytes).unwrap_or_else(|| "256 MB".into())), format!("All {} of video memory", bytes(g.vram)))
                    .why(format!("Without it, the processor fills your {}'s memory through a small window, one piece at a time. AMD calls the same feature Smart Access Memory.", short(g)))
                    .impact(if arc { Level::High } else { Level::Medium }, if arc { "Large. Intel Arc cards are designed to run with it." } else { "Usually 0 to 10% in games, at no cost." })
                    .open(&["recovery"])
                    .command(cmd(g))
                    .guide(
                        "About 5 minutes",
                        format!("These are two switches in the BIOS of your {}.", b.name),
                        vec![
                            b.enter(),
                            step("Turn off legacy mode first", format!("If it is on, go to {}. Resizable BAR needs pure UEFI mode.", b.csm)),
                            step("Turn it on", format!("Go to {}.", b.rebar)),
                            b.save(""),
                        ],
                    )
                    .caution("Only turn CSM off if Windows already starts in UEFI mode. The Motherboard page shows the boot mode.")
                    .done()
            }
            Some(false) => vec![],
            None => unknown(id, "gpu", "Resizable BAR", "The driver does not report how much video memory the processor can reach."),
        });
    }
    out
}

fn driver(f: &Facts) -> Vec<Verdict> {
    let mut out = vec![];
    for g in f.gpu.iter().flat_map(|g| g.list.iter()).filter(|g| matches!(g.vendor.as_str(), "NVIDIA" | "AMD" | "Intel")) {
        let id = format!("gpu-driver:{}", g.vendor);
        let version = g.driver.clone().unwrap_or_default();
        let Some(days) = g.driver_age_days else {
            out.extend(unknown(id, "gpu", format!("{} driver age", g.vendor), "The driver does not carry a release date."));
            continue;
        };
        let day = g.driver_date.as_deref().and_then(Date::parse).map(|d| d.pretty()).unwrap_or_default();
        if days <= 120 {
            out.extend(pass(id, "gpu", format!("{} driver is recent", g.vendor), format!("{version} from {day}")));
            continue;
        }
        let (site, tool) = match g.vendor.as_str() {
            "NVIDIA" => ("nvidia.com/drivers", "NVIDIA App"),
            "AMD" => ("amd.com/support", "AMD Software: Adrenalin Edition"),
            _ => ("intel.com/support", "Intel Driver & Support Assistant"),
        };
        let nv = g.vendor == "NVIDIA" && crate::actions::available().iter().any(|a| a.id == "nvidia-app");
        let old = days > 270;
        out.extend(
            find(id, if old { Severity::Warning } else { Severity::Optimization }, "gpu", format!("Graphics driver is {} old", age(days)))
                .values(format!("{version} from {day}"), "A driver from the last 3 months")
                .why(format!("{} ships new drivers about every month, with fixes and tuning for new games on cards like your {}.", g.vendor, short(g)))
                .impact(if old { Level::Medium } else { Level::Low }, "Mostly fixes for crashes and glitches in new games, sometimes higher frame rates.")
                .open(if nv { &["nvidia-app", "update-optional"] } else { &["update-optional", "devices"] })
                .command(cmd(g))
                .guide(
                    "About 10 minutes",
                    format!("Update the driver of your {}.", g.name),
                    vec![
                        if nv {
                            step_open("Open the NVIDIA App", "Go to Drivers and choose Download if a newer Game Ready Driver is listed.", "nvidia-app")
                        } else {
                            step("Get the driver from the maker", format!("Open {site} in your browser, or {tool} if you have it, and pick {}.", g.name))
                        },
                        step("Install", "Choose Express or Custom install. The screen goes black for a few seconds. That is normal."),
                        step("Check", "Restart if asked, open CORE and press Re-scan."),
                    ],
                )
                .caution(if g.vendor == "NVIDIA" { "If everything you play runs well, staying on a driver that works is also fine." } else { "Only download drivers from the maker's own site, never from a driver updater ad." })
                .done(),
        );
    }
    out
}

fn hags(f: &Facts) -> Vec<Verdict> {
    let mut out = vec![];
    for g in cards(f) {
        let id = format!("gpu-hags:{}", g.name);
        match (g.hags_supported, g.hags_enabled) {
            (Some(true), Some(false)) => {
                let fg = ["RTX 40", "RTX 50"].iter().any(|s| g.name.contains(s));
                out.extend(
                    find(id, Severity::Optimization, "gpu", "Hardware-accelerated GPU scheduling is off")
                        .values("Off", "On")
                        .why(format!("With it on, the {} manages its own memory instead of asking the processor to do it.{}", short(g), if fg { " DLSS Frame Generation will not work without it." } else { "" }))
                        .impact(if fg { Level::Medium } else { Level::Low }, if fg { "Unlocks DLSS Frame Generation and slightly lowers delay." } else { "Slightly lower delay and processor load in some games." })
                        .open(&["graphics"])
                        .command("Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers' | Select-Object HwSchMode  # 2 = on, 1 = off, empty = never changed")
                        .guide(
                            "About 2 minutes",
                            "This is a switch in Windows settings.",
                            vec![
                                step_open("Open Graphics settings", "Choose Advanced graphics settings, or Change default graphics settings on older versions.", "graphics"),
                                step("Turn it on", "Switch on Hardware-accelerated GPU scheduling."),
                                step("Restart", "It only takes effect after a restart. Then open CORE and press Re-scan."),
                            ],
                        )
                        .done(),
                );
            }
            (Some(true), Some(true)) => out.extend(pass(id, "gpu", "Hardware-accelerated GPU scheduling is on", "Needed for DLSS Frame Generation")),
            _ => {}
        }
    }
    out
}

fn temperature(f: &Facts) -> Vec<Verdict> {
    let Some(p) = &f.power else { return vec![] };
    let mut out = vec![];
    for s in p.sensors.iter().filter(|s| s.source == "Graphics driver") {
        let id = format!("gpu-temp:{}", s.name);
        let limit = s.warn.unwrap_or(88.0);
        if s.celsius < limit - 8.0 {
            out.extend(pass(id, "gpu", "Graphics card temperature is fine", format!("{:.0} °C, limit {limit:.0} °C", s.celsius)));
            continue;
        }
        let over = s.celsius >= limit;
        out.extend(
            find(id, if over { Severity::Critical } else { Severity::Warning }, "power", "Graphics card is running hot")
                .values(format!("{:.0} °C", s.celsius), format!("Below {:.0} °C", limit - 8.0))
                .why(format!("At {limit:.0} °C the {} slows itself down to stay safe, so you lose performance and the fans get loud.", s.name))
                .impact(if over { Level::High } else { Level::Medium }, "Steadier frame rates, less noise and a longer life for the card.")
                .open(&["taskmgr"])
                .guide(
                    "About 20 minutes",
                    "Heat problems are nearly always dust or airflow.",
                    vec![
                        step("Clean it", "Shut down, unplug the PC and blow out the card's fans and heatsink with compressed air. Hold the fans still while you do."),
                        step("Give it air", "Keep the PC off carpet and a few centimeters from the wall. Make sure at least one case fan blows in and one blows out."),
                        step("Check what is loading it", "In Task Manager, sort by GPU to see whether something is using the card in the background."),
                    ],
                )
                .done(),
        );
    }
    out
}
