use super::*;
use crate::util::{age, bits_per_sec, Date};

pub const RULES: [Rule; 3] = [ethernet, wifi, driver];

fn ethernet(f: &Facts) -> Vec<Verdict> {
    let (Some(n), Some(b)) = (&f.network, &f.board) else { return vec![] };
    let mut out = vec![];
    for a in n.adapters.iter().filter(|a| a.kind == "ethernet" && a.physical && a.up) {
        let id = format!("net-link:{}", a.name);
        let (Some(now), Some(max)) = (a.link_bps, a.max_bps) else {
            out.extend(unknown(id, "network", format!("{} link speed", a.name), "The network driver does not list the speeds it supports."));
            continue;
        };
        if now >= max {
            out.extend(pass(id, "network", format!("{} is linked at full speed", a.name), bits_per_sec(now)));
            continue;
        }
        let mb = |bps: u64| (bps as f64 / 8e6 * 0.94).round() as u64;
        let fixed = a.speed_setting_auto == Some(false);
        let setting = a.speed_setting.clone().unwrap_or_default();
        let mut steps = vec![
            step("Try another cable first", format!("A cable or plug with a single broken wire falls back to exactly {}. Use one marked Cat 5e, Cat 6 or better.", bits_per_sec(now))),
            step("Try another port on the router", format!("Many internet provider routers have some ports that only do 100 Mbps. Use one marked {} or Gigabit. If the cable goes through a wall socket or a switch, plug straight into the router to rule those out.", bits_per_sec(max))),
        ];
        if fixed {
            steps.push(step_open(
                "Set the speed back to automatic",
                format!("Right-click {}, then Properties > Configure > Advanced > Speed & Duplex. It is fixed at \"{setting}\" now. Choose Auto Negotiation, because the adapter and router have to agree on the speed themselves.", a.name),
                "adapters",
            ));
        }
        steps.push(step_open("Update the network driver", format!("Get the LAN driver for {} from {}.", b.product.as_deref().unwrap_or("your motherboard"), bios::of(f).site), "devices"));
        steps.push(step("Check", "Press Re-scan here. The link speed updates right away."));
        out.extend(
            find(id, Severity::Warning, "network", format!("{} is running at {} of its speed", a.name, fraction(now, max)))
                .values(bits_per_sec(now), bits_per_sec(max))
                .why(format!(
                    "Your {} supports {}, but the connection to the router or switch settled on {}.{} The usual cause is the cable or the port at the other end.",
                    a.device,
                    bits_per_sec(max),
                    bits_per_sec(now),
                    if fixed { format!(" The driver is even set to \"{setting}\", so something outside the PC is holding it back.") } else { String::new() }
                ))
                .impact(Level::High, format!("Downloads and copies on your network stop at about {} MB/s. A full-speed link allows about {} MB/s, if your internet plan is that fast.", mb(now), mb(max)))
                .open(&["adapters", "devices"])
                .command("Get-NetAdapter | Format-Table Name, InterfaceDescription, Status, LinkSpeed")
                .guide("About 5 minutes", "Start with the cable. It is the cause most of the time and costs nothing to test.", steps)
                .done(),
        );
    }
    out
}

fn fraction(now: u64, max: u64) -> String {
    match max / now.max(1) {
        2 => "half".into(),
        n @ 3..=9 => format!("1/{n}"),
        10 => "a tenth".into(),
        25 => "1/25".into(),
        n => format!("1/{n}"),
    }
}

fn wifi(f: &Facts) -> Vec<Verdict> {
    let Some(n) = &f.network else { return vec![] };
    let mut out = vec![];
    for a in n.adapters.iter().filter(|a| a.kind == "wifi" && a.up) {
        let id = format!("net-wifi:{}", a.name);
        let Some(sig) = a.wifi_signal else {
            out.extend(unknown(id, "network", "Wi-Fi signal", "Windows hides Wi-Fi details while location access is off."));
            continue;
        };
        let slow_band = a.wifi_band.as_deref().is_some_and(|b| b.starts_with("2.4"));
        if sig >= 60 && !slow_band {
            out.extend(pass(id, "network", "Wi-Fi signal is good", format!("{sig}% on {}", a.wifi_band.as_deref().unwrap_or("an unknown band"))));
            continue;
        }
        out.extend(
            find(id, Severity::Optimization, "network", if sig < 60 { "Wi-Fi signal is weak" } else { "Wi-Fi is on the slow 2.4 GHz band" })
                .values(format!("{sig}% on {}", a.wifi_band.as_deref().unwrap_or("an unknown band")), "Above 60% on 5 or 6 GHz")
                .why("2.4 GHz is crowded and slow, and a weak signal forces data to be sent again. Both cause lag spikes.")
                .impact(Level::Medium, "Faster downloads and steadier ping.")
                .open(&["wifi"])
                .command("netsh wlan show interfaces")
                .guide(
                    "About 5 minutes",
                    "Get closer to the router, in distance or in band.",
                    vec![
                        step_open("Join the 5 or 6 GHz network", "If your router shows two names, choose the one ending in 5G. If it shows one name, turn on band steering in the router.", "wifi"),
                        step("Move the antenna", "Put the PC's antenna on the desk, not behind the case. Even half a meter helps."),
                        step("Use a cable for games", "Ethernet beats Wi-Fi for steady ping every time."),
                    ],
                )
                .done(),
        );
    }
    out
}

fn driver(f: &Facts) -> Vec<Verdict> {
    let (Some(s), Some(_), Some(n)) = (&f.system, &f.board, &f.network) else { return vec![] };
    let Some(a) = n.adapters.iter().find(|a| a.kind == "ethernet" && a.physical && a.up) else { return vec![] };
    let Some(d) = s.drivers.iter().find(|d| d.role == "Network" && d.device == a.device) else { return vec![] };
    let basic = d.provider.as_deref() == Some("Microsoft");
    let days = d.age_days.unwrap_or(0);
    let version = d.version.clone().unwrap_or_default();
    if days < 3 * 365 {
        return pass("net-driver", "network", "Network driver is up to date enough", version);
    }
    let day = d.date.as_deref().and_then(Date::parse).map(|d| d.pretty()).unwrap_or_default();
    let b = bios::of(f);
    find("net-driver", Severity::Optimization, "network", format!("Network driver is {} old", age(days)))
        .values(format!("{version} from {day}"), "The current driver from the maker")
        .why(format!("{} is running on {}. The maker's driver adds fixes for link speed, sleep and dropped connections.", a.device, if basic { "the basic driver that ships with Windows" } else { "a very old driver" }))
        .impact(Level::Low, "Fewer dropouts and better control over link speed.")
        .open(&["devices", "update-optional"])
        .command("Get-NetAdapter | Format-Table Name, DriverProvider, DriverVersion, DriverDate")
        .guide(
            "About 5 minutes",
            format!("Install the LAN driver made for your {}.", b.board),
            vec![
                step_open("Look in Optional updates first", "Windows sometimes has the maker's driver ready under Driver updates.", "update-optional"),
                step("Or get it from the board maker", format!("Open {} in your browser, search for {}, and download the newest LAN driver.", b.site, b.board)),
                step("Install and check", "Run the installer, restart, then press Re-scan here."),
            ],
        )
        .done()
}
