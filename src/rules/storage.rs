use super::*;
use crate::facts::Drive;
use crate::util::{bytes, bytes_marketing, commas};

pub const RULES: [Rule; 7] = [space, hard_disk, health, temperature, trim, link, room];
const DISKS: &str = "Get-PhysicalDisk | Format-Table FriendlyName, MediaType, BusType, HealthStatus, OperationalStatus";

fn space(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.storage else { return vec![] };
    let mut out = vec![];
    for v in s.volumes.iter().filter(|v| !v.removable && v.size > 8 << 30) {
        let id = format!("stor-space:{}", v.letter);
        let pct = v.free as f64 / v.size as f64 * 100.0;
        let name = if v.system { format!("Windows drive ({})", v.letter) } else { format!("Drive {}", v.letter) };
        if pct >= 15.0 {
            out.extend(pass(id, "storage", format!("{name} has free space"), format!("{} free, {pct:.0}%", bytes(v.free))));
            continue;
        }
        let severe = pct < 7.0 && v.system;
        out.extend(
            find(id, if severe { Severity::Critical } else if v.system { Severity::Warning } else { Severity::Optimization }, "storage", format!("{name} is nearly full"))
                .values(format!("{} free ({pct:.0}%)", bytes(v.free)), format!("At least {} free (15%)", bytes((v.size as f64 * 0.15) as u64)))
                .why(if v.system { "Windows needs room for updates, the page file and temporary files. SSDs also slow down and wear faster when they are almost full." } else { "SSDs slow down when almost full, and downloads or saves can fail without warning." })
                .impact(if v.system { Level::High } else { Level::Low }, "Reliable updates and a faster drive.")
                .open(&["storage", "apps", "cleanup"])
                .command("Get-Volume | Where-Object DriveLetter | Format-Table DriveLetter, FileSystemLabel, SizeRemaining, Size")
                .guide(
                    "About 10 minutes",
                    format!("Free up about {} on {}.", bytes(((v.size as f64 * 0.15) as u64).saturating_sub(v.free)), v.letter),
                    vec![
                        step_open("See what is using space", "Open Storage and click a category. Temporary files are the safest place to start.", "storage"),
                        step_open("Remove big programs and games", "Sort by size and uninstall what you no longer use. Saves are usually kept in the cloud, but check first.", "apps"),
                        step("Empty the Recycle Bin and Downloads", "These are often the biggest surprises. Look through Downloads before deleting anything."),
                        step("Check", "Press Re-scan here. This warning disappears above 15%."),
                    ],
                )
                .done(),
        );
    }
    out
}

fn system_drive(f: &Facts) -> Option<&Drive> {
    f.storage.as_ref()?.drives.iter().find(|d| d.boot)
}

fn hard_disk(f: &Facts) -> Vec<Verdict> {
    let Some(d) = system_drive(f) else { return vec![] };
    if d.media != "HDD" {
        return if d.media == "SSD" { pass("stor-hdd", "storage", "Windows runs from an SSD", format!("{} ({})", d.model, d.bus)) } else { vec![] };
    }
    find("stor-hdd", Severity::Warning, "storage", "Windows is installed on a hard disk")
        .values(format!("{} (hard disk)", d.model), "An SSD")
        .why("A hard disk has to move an arm for every small file. Windows reads thousands of them, so starting up and opening programs is slow no matter how fast the rest of the PC is.")
        .impact(Level::High, "The most noticeable upgrade possible: Windows starts in seconds and programs open right away.")
        .command(DISKS)
        .guide(
            "About an hour once you have the SSD",
            "Move Windows to an SSD.",
            vec![
                step("Buy an SSD", format!("{} or larger. Use an M.2 NVMe drive if your board has a free socket, otherwise a 2.5-inch SATA SSD.", bytes_marketing(d.size.min(1_000_000_000_000).max(500_000_000_000)))),
                step("Copy the drive", "Most SSD makers offer a free cloning tool. Back up important files first."),
                step("Start from the SSD", "Choose it as the first boot device in the BIOS. Keep the old disk for files."),
            ],
        )
        .done()
}

fn health(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.storage else { return vec![] };
    let mut out = vec![];
    for d in s.drives.iter().filter(|d| !d.removable) {
        let id = format!("stor-health:{}:{}", d.index, d.model);
        let mut bad = vec![];
        if d.healthy == Some(false) {
            bad.push(format!("Windows reports it as {}", d.health.as_deref().unwrap_or("unhealthy").to_lowercase()));
        }
        if d.critical_warning.is_some_and(|c| c != 0) {
            bad.push("its health log raises a critical warning".into());
        }
        if d.spare.is_some_and(|s| s <= 10) {
            bad.push(format!("only {}% of its spare blocks are left", d.spare.unwrap_or(0)));
        }
        if d.media_errors.is_some_and(|e| e > 0) {
            bad.push(format!("{} errors while reading or writing", commas(d.media_errors.unwrap_or(0))));
        }
        let worn = d.wear_used.filter(|&w| w >= 80);
        if bad.is_empty() && worn.is_none() {
            let known = [d.wear_used.map(|w| format!("{w}% of its rated life used")), d.hours.map(|h| format!("{} hours on", commas(h)))];
            let known: Vec<String> = known.into_iter().flatten().collect();
            if d.healthy.is_none() && known.is_empty() {
                out.extend(unknown(id, "storage", format!("Health of {}", d.model), "The drive does not answer health questions."));
            } else {
                out.extend(pass(id, "storage", format!("{} is healthy", d.model), if known.is_empty() { "Windows reports no problem. Run CORE as administrator for wear and hours.".into() } else { join(&known) }));
            }
            continue;
        }
        let failing = !bad.is_empty();
        if let Some(w) = worn {
            bad.push(format!("{w}% of its rated life is used"));
        }
        out.extend(
            find(id, if failing { Severity::Critical } else { Severity::Warning }, "storage", if failing { format!("{} may be failing", d.model) } else { format!("{} is nearly worn out", d.model) })
                .values(join(&bad), "No errors and life to spare")
                .why("The drive is telling you it has problems. Drives in this state can stop working without another warning.")
                .impact(Level::High, "Your files. Back them up before anything else.")
                .open(&["storage", "disks"])
                .command(DISKS)
                .guide(
                    "Start today",
                    format!("Protect what is on {} first, then replace it.", d.model),
                    vec![
                        step("Back up now", "Copy documents, photos and saves to another drive or to the cloud. Do not run repair or defrag tools first, because they add wear."),
                        step("Replace the drive", "Many SSDs have a 3 to 5 year warranty. Check the maker's site with the serial number from the Storage page."),
                        step("Move Windows", "Clone the old drive with the new drive's own tool while it still works."),
                    ],
                )
                .done(),
        );
    }
    out
}

fn temperature(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.storage else { return vec![] };
    let mut out = vec![];
    for d in &s.drives {
        let Some(t) = d.temp_c else { continue };
        let id = format!("stor-temp:{}", d.index);
        let limit = d.temp_warn_c.unwrap_or(if d.media == "HDD" { 55 } else { 80 });
        // Some drives declare a far-off limit, but NAND ages faster above 70 °C on any of them
        let warm = (limit - 8).min(70);
        if t < warm {
            out.extend(pass(id, "storage", format!("{} is cool", d.model), format!("{t} °C")));
            continue;
        }
        out.extend(
            find(id, if t >= limit { Severity::Critical } else { Severity::Warning }, "storage", format!("{} is running hot", d.model))
                .values(format!("{t} °C"), format!("Below {warm} °C"))
                .why(format!("The drive's own limit is {limit} °C. SSDs slow down sharply near it to protect themselves, and heat shortens their life."))
                .impact(Level::Medium, "Steady copy speeds and a longer life for the drive.")
                .guide(
                    "About 15 minutes",
                    "Help the drive get rid of heat.",
                    vec![
                        step("Use a heatsink", "Fit the motherboard's M.2 cover with its thermal pad, or a small stick-on heatsink. Remove the plastic film from the pad."),
                        step("Move air past it", "An M.2 drive under the graphics card gets hot. A case fan that blows across the board helps a lot."),
                        step("Check", "Copy a large file, then press Re-scan."),
                    ],
                )
                .done(),
        );
    }
    out
}

fn trim(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.storage else { return vec![] };
    let ssd: Vec<_> = s.drives.iter().filter(|d| d.media == "SSD" && !d.removable).collect();
    if ssd.is_empty() {
        return vec![];
    }
    let off: Vec<String> = ssd.iter().filter(|d| d.trim == Some(false)).map(|d| d.model.clone()).collect();
    if off.is_empty() {
        return pass("stor-trim", "storage", "TRIM is on", "Windows tells the SSD which blocks are free");
    }
    find("stor-trim", Severity::Warning, "storage", "TRIM is not active")
        .values(join(&off), "TRIM active on every SSD")
        .why("TRIM tells an SSD which data you deleted. Without it the drive keeps copying old data around, gets slower and wears faster.")
        .impact(Level::Medium, "Keeps the drive as fast as when it was new.")
        .open(&["defrag"])
        .command("fsutil behavior query DisableDeleteNotify")
        .guide(
            "About 2 minutes",
            "Let Windows look after the SSD again.",
            vec![
                step_open("Optimize once", "Select the SSD and choose Optimize. For an SSD this sends TRIM, it does not defragment.", "defrag"),
                step("Keep it scheduled", "In the same window, make sure Scheduled optimization is on."),
                step("Still off?", "Then TRIM was turned off with a command or a tweaking tool. Undo that change in the tool you used."),
            ],
        )
        .done()
}

fn link(f: &Facts) -> Vec<Verdict> {
    let Some(s) = &f.storage else { return vec![] };
    let mut out = vec![];
    for d in &s.drives {
        let Some(l) = &d.link else { continue };
        let (Some(w), Some(g)) = (l.width, l.gen) else { continue };
        let id = format!("stor-link:{}", d.index);
        let text = |g: u32, w: u32| format!("PCIe {g}.0 x{w}");
        let (mw, mg) = (l.max_width.unwrap_or(w), l.max_gen.unwrap_or(g));
        let slot = l.slot_gen.unwrap_or(mg);
        if w >= mw && g >= mg {
            out.extend(pass(id, "storage", format!("{} runs at full link speed", d.model), text(g, w)));
        } else if w >= mw && l.slot_gen.is_some_and(|s| g >= s) {
            out.extend(pass(id, "storage", format!("{} runs as fast as its socket allows", d.model), format!("{}. The drive could do {}, but this board's M.2 socket is PCIe {slot}.0.", text(g, w), text(mg, mw))));
        } else if w >= mw && l.slot_gen.is_none() {
            out.extend(unknown(id, "storage", format!("Link speed of {}", d.model), format!("Runs at {} and could do {}. The board does not say whether its socket is the limit. The manual lists the speed of each M.2 socket.", text(g, w), text(mg, mw))));
        } else {
            out.extend(
                find(id, Severity::Optimization, "storage", format!("{} is running below its link speed", d.model))
                    .values(text(g, w), text(mg.min(slot), mw))
                    .why("The drive negotiated a slower connection than both it and the socket support. A drive that is not fully seated or a socket that shares lanes can cause this.")
                    .impact(Level::Low, "Faster copies of large files. Games and Windows feel about the same.")
                    .command(DISKS)
                    .guide(
                        "About 10 minutes",
                        "Check how the drive is fitted.",
                        vec![
                            step("Reseat the drive", "Shut down, unplug, loosen the M.2 screw, slide the drive out and push it back in fully before tightening the screw."),
                            step("Try the main socket", "The M.2 socket nearest the processor is usually the fastest one."),
                            step("Check", "Start Windows and press Re-scan here."),
                        ],
                    )
                    .done(),
            );
        }
    }
    out
}

fn room(f: &Facts) -> Vec<Verdict> {
    let (Some(s), Some(b)) = (&f.storage, &f.board) else { return vec![] };
    let Some(free) = b.m2_slots_free.filter(|&n| n > 0) else { return vec![] };
    let nvme = s.drives.iter().any(|d| d.bus == "NVMe");
    let tight = s.total > 0 && (s.free as f64) < s.total as f64 * 0.25;
    if nvme && !tight {
        return vec![];
    }
    find("stor-m2", Severity::Upgrade, "storage", format!("Free M.2 socket for {} SSD", if nvme { "a second" } else { "a fast" }))
        .values(format!("{free} free M.2 socket{}", if free == 1 { "" } else { "s" }), if nvme { "A second NVMe SSD for games and files" } else { "An NVMe SSD for Windows" })
        .why(if nvme { "Your drives are filling up and the board still has room for another SSD." } else { "NVMe drives are several times faster than SATA drives and need no cables." })
        .impact(Level::Medium, if nvme { "More space without replacing anything." } else { "Faster starts, updates and game loading." })
        .open(&["storage"])
        .command(DISKS)
        .guide(
            "About 15 minutes once you have the drive",
            format!("Fit an SSD in your {}.", b.product.as_deref().unwrap_or("motherboard")),
            vec![
                step("Check the socket", "Look in the manual for the length (2280 is the usual one) and the PCIe generation."),
                step("Fit it", "Shut down, unplug, slide the drive in at an angle, press it flat and tighten the screw. Reuse the heatsink if there is one."),
                step_open("Set it up", "Windows asks to initialize the new drive. Choose GPT, then create a new volume.", "disks"),
            ],
        )
        .done()
}
