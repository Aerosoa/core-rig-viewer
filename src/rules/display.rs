use super::*;
use crate::util::hz;

pub const RULES: [Rule; 3] = [refresh, native, wrong_port];
const CMD: &str = "Get-CimInstance Win32_VideoController | Format-Table Name, CurrentHorizontalResolution, CurrentVerticalResolution, CurrentRefreshRate, MaxRefreshRate";

fn refresh(f: &Facts) -> Vec<Verdict> {
    let Some(d) = &f.displays else { return vec![] };
    let mut out = vec![];
    for d in &d.list {
        let id = format!("disp-refresh:{}", d.name);
        let Some(max) = d.max_hz else {
            out.extend(unknown(id, "displays", format!("Refresh rate of {}", d.name), "Windows lists no modes for this display."));
            continue;
        };
        if d.hz + 1.5 >= max {
            out.extend(pass(id, "displays", format!("{} runs at its highest refresh rate", d.name), hz(d.hz)));
            continue;
        }
        let big = max >= d.hz * 1.5;
        out.extend(
            find(id, Severity::Warning, "displays", format!("{} is not running at its full refresh rate", d.name))
                .values(hz(d.hz), hz(max))
                .why(format!("Your {} can show {:.0} pictures a second at {} × {}, but Windows is only sending {:.0}. Windows often falls back to 60 Hz after a driver update or a new cable.", d.name, max, d.width, d.height, d.hz))
                .impact(if big { Level::High } else { Level::Low }, if big { "The biggest free upgrade there is: everything looks and feels smoother." } else { "Slightly smoother motion." })
                .open(&["display-advanced"])
                .command(CMD)
                .guide(
                    "About 1 minute",
                    format!("Change the refresh rate of {}.", d.name),
                    vec![
                        step_open("Open Advanced display", format!("If you have more than one monitor, choose {} at the top.", d.name), "display-advanced"),
                        step("Pick the highest rate", format!("Under Choose a refresh rate, select {}. The screen blinks once.", hz(max))),
                        step("Not listed?", format!("Use the {} cable that came with the monitor, plugged into the graphics card. Older HDMI cables cannot carry high refresh rates.", if d.connection == "HDMI" { "DisplayPort" } else { d.connection.as_str() })),
                        step("Check in games", "Set the same refresh rate in each game's video settings, then press Re-scan here."),
                    ],
                )
                .done(),
        );
    }
    out
}

fn native(f: &Facts) -> Vec<Verdict> {
    let Some(d) = &f.displays else { return vec![] };
    let mut out = vec![];
    for d in &d.list {
        let Some((w, h)) = d.native_width.zip(d.native_height) else { continue };
        let id = format!("disp-native:{}", d.name);
        let (aw, ah) = if d.rotation % 180 == 90 { (d.height, d.width) } else { (d.width, d.height) };
        // Virtual super resolution runs above native on purpose
        if aw * ah >= w * h {
            out.extend(pass(id, "displays", format!("{} runs at its native resolution", d.name), format!("{w} × {h}")));
            continue;
        }
        out.extend(
            find(id, Severity::Warning, "displays", format!("{} is not using its native resolution", d.name))
                .values(format!("{} × {}", d.width, d.height), format!("{w} × {h}"))
                .why("A flat panel has a fixed number of pixels. Any other resolution is stretched to fit, so text and edges look soft.")
                .impact(Level::Medium, "Sharper text and pictures everywhere in Windows.")
                .open(&["display"])
                .command(CMD)
                .guide(
                    "About 1 minute",
                    format!("Set {} to {w} × {h}.", d.name),
                    vec![
                        step_open("Open Display settings", format!("Select {} at the top if you have more than one monitor.", d.name), "display"),
                        step("Choose the recommended resolution", format!("Under Scale & layout, set Display resolution to {w} × {h} (Recommended).")),
                        step("Text too small?", "Raise Scale to 125% or 150% instead of lowering the resolution."),
                    ],
                )
                .done(),
        );
    }
    out
}

fn wrong_port(f: &Facts) -> Vec<Verdict> {
    let (Some(d), Some(g), Some(o)) = (&f.displays, &f.gpu, &f.overview) else { return vec![] };
    let Some(card) = g.list.iter().find(|g| g.kind == "discrete") else { return vec![] };
    // Laptops route the panel through the integrated GPU by design
    if o.laptop || d.list.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    for d in &d.list {
        let Some(on) = g.list.iter().find(|g| g.luid == d.gpu_luid) else { continue };
        let id = format!("disp-port:{}", d.name);
        if on.kind != "integrated" {
            out.extend(pass(id, "displays", format!("{} is plugged into the graphics card", d.name), on.name.clone()));
            continue;
        }
        out.extend(
            find(id, Severity::Warning, "displays", format!("{} is plugged into the motherboard", d.name))
                .values(format!("Connected to {}", on.name), format!("Connected to {}", card.name))
                .why(format!("The cable goes to the motherboard's own port, so every frame your {} draws has to be copied through the much weaker built-in graphics.", card.name))
                .impact(Level::High, "Higher frame rates, less delay, and G-SYNC or FreeSync start working.")
                .open(&["display-advanced"])
                .guide(
                    "About 2 minutes",
                    "Move one cable.",
                    vec![
                        step("Find the right ports", "Look at the back of the PC. The graphics card's ports sit lower down and are horizontal. The motherboard's are near the USB ports and are vertical."),
                        step("Move the cable", format!("Unplug {} from the motherboard and plug it into the graphics card.", d.name)),
                        step_open("Set the refresh rate", "Windows may start at 60 Hz on the new port. Pick the highest rate, then press Re-scan here.", "display-advanced"),
                    ],
                )
                .done(),
        );
    }
    out
}
