use super::Shared;
use crate::facts::{Adapter, Network};
use crate::model::{Output, Raw, Row, Section, Sens, Status};
use crate::util::{bits_per_sec, bytes};
use crate::win::net::{self, Driver, Nic};
use crate::win::wlan::{self, Link};
use crate::win::{pnp, wmi};
use serde_json::json;

pub fn collect(shared: &Shared) -> Output<Network> {
    let mut raw = Raw::default();
    let nics = net::adapters();
    let links = wlan::links();
    let all = wmi::fetch(&mut raw, r"root\StandardCimv2", "SELECT * FROM MSFT_NetAdapter").unwrap_or_default();
    raw.put("IP Helper adapters", &nics);
    raw.put("Wi-Fi service", if links.is_empty() { json!({ "unavailable": "No Wi-Fi adapter on this PC." }) } else { json!(links) });
    let mut f = Network::default();
    let mut rows: Vec<(Adapter, Section)> = vec![];
    for n in &nics {
        let kind = kind(n);
        // Filter drivers and kernel tunnels are plumbing, not adapters people know
        if kind == "tunnel" && !n.up {
            continue;
        }
        let drv = net::driver(&n.guid, shared.devices());
        let dev = drv.instance_id.as_deref().and_then(|id| shared.devices().iter().find(|d| d.id.eq_ignore_ascii_case(id)));
        let wifi = links.iter().find(|l| l.guid.eq_ignore_ascii_case(&n.guid));
        raw.put(format!("Driver settings : {}", n.name), &drv);
        let a = fact(n, kind, &drv, wifi);
        let s = section(&a, n, &drv, dev, wifi);
        rows.push((a, s));
    }
    // Switched-off adapters vanish from IP Helper but people still want to see them
    for o in all.iter().filter(|o| o.b("Hidden") != Some(true) && (o.u("State") == Some(3) || o.u("InterfaceAdminStatus") == Some(2))) {
        let index = o.u("InterfaceIndex").unwrap_or(0) as u32;
        if nics.iter().any(|n| n.index == index) {
            continue;
        }
        let real = o.b("HardwareInterface") == Some(true);
        let (name, device) = (o.s("Name").unwrap_or_default(), o.s("InterfaceDescription").unwrap_or_default());
        let kind = match (real, o.u("NdisPhysicalMedium")) {
            (_, Some(9)) => "wifi",
            (true, _) => "ethernet",
            _ => "virtual",
        };
        let s = Section::new(
            &name,
            vec![
                Row::new("Adapter", &device),
                Row::new("Kind", if real { "Physical" } else { "Virtual" }),
                Row::new("Status", "Turned off").status(Status::Off).note("Disabled in Network Connections."),
                Row::new("MAC address", o.s("PermanentAddress").map(|m| mac(&m))).sens(Sens::Mac).mono(),
                Row::new("Driver version", o.s("DriverVersionString").or_else(|| o.s("DriverVersion"))).mono(),
            ],
        );
        rows.push((Adapter { name, device, kind: kind.into(), index, physical: real, ..Default::default() }, s.sub("Turned off").folded()));
    }
    rows.sort_by_key(|(a, _)| (!a.up, !a.physical, a.kind != "ethernet" && a.kind != "wifi", a.name.clone()));
    let online = rows.iter().find(|(a, _)| a.default_route);
    let gw = nics.iter().find(|n| online.is_some_and(|(a, _)| a.index == n.index));
    let offline = "No adapter has a route to the internet right now.";
    let mut sections = vec![Section::new(
        "Connection",
        vec![
            Row::new("Main connection", online.map(|(a, _)| a.name.clone())).otherwise("None", offline),
            Row::new("Link speed", online.and_then(|(a, _)| a.link_bps).map(bits_per_sec)).otherwise("None", offline),
            Row::new("Local IP address", gw.and_then(|n| n.ipv4.first().cloned())).sens(Sens::Ip).mono().otherwise("None", offline),
            Row::new("Router", gw.and_then(|n| n.gateways.first().cloned())).sens(Sens::Ip).mono().otherwise("None", offline),
            Row::new("DNS servers", gw.map(|n| n.dns.join(", "))).sens(Sens::Ip).mono().otherwise("None", offline),
            Row::new("Public IP address", "Not looked up").status(Status::Off).note("Finding it would mean contacting a website. CORE never connects to the internet."),
        ],
    )];
    for (a, s) in rows {
        f.adapters.push(a);
        sections.push(s);
    }
    Output { sections, facts: f, raw }
}

/// "02005E10A0B1" -> "02:00:5E:10:A0:B1"
fn mac(s: &str) -> String {
    let h: String = s.chars().filter(char::is_ascii_hexdigit).collect();
    h.as_bytes().chunks(2).map(|c| String::from_utf8_lossy(c).to_uppercase()).collect::<Vec<_>>().join(":")
}

fn kind(n: &Nic) -> &'static str {
    let d = n.description.to_ascii_lowercase();
    if n.medium == 10 || d.contains("bluetooth") {
        "bluetooth"
    } else if n.if_type == 71 {
        if n.hardware || n.connector { "wifi" } else { "virtual" }
    } else if n.if_type == 6 {
        if n.hardware && n.connector { "ethernet" } else { "virtual" }
    } else if n.if_type == 131 {
        "tunnel"
    } else if n.if_type == 243 || n.if_type == 244 {
        "cellular"
    } else {
        "virtual"
    }
}

fn fact(n: &Nic, kind: &str, d: &Driver, w: Option<&Link>) -> Adapter {
    let physical = matches!(kind, "ethernet" | "wifi" | "cellular" | "bluetooth");
    Adapter {
        name: n.name.clone(),
        device: n.description.clone(),
        kind: kind.into(),
        index: n.index,
        physical,
        up: n.up,
        link_bps: n.rx_bps.filter(|_| n.up),
        max_bps: d.max_bps,
        speed_setting: d.speed_setting.clone(),
        speed_setting_auto: d.speed_setting_auto,
        default_route: n.up && !n.gateways.is_empty(),
        wifi_signal: w.and_then(|w| w.signal_pct),
        wifi_band: w.and_then(|w| w.band).map(str::to_string),
    }
}

fn section(a: &Adapter, n: &Nic, d: &Driver, dev: Option<&pnp::Device>, w: Option<&Link>) -> Section {
    let kind = match a.kind.as_str() {
        "ethernet" => "Ethernet",
        "wifi" => "Wi-Fi",
        "bluetooth" => "Bluetooth",
        "cellular" => "Cellular",
        "tunnel" => "Tunnel",
        _ => "Virtual",
    };
    let state = if n.up { "Connected" } else if a.kind == "ethernet" { "Cable unplugged or turned off" } else { "Not connected" };
    let slow = matches!((a.link_bps, a.max_bps), (Some(l), Some(m)) if l < m);
    let speed = Row::new("Link speed", a.link_bps.map(bits_per_sec)).status(if slow { Status::Warn } else { Status::Ok });
    let mut rows = vec![
        Row::new("Adapter", &n.description),
        Row::new("Kind", kind),
        Row::new("Status", state).status(if n.up { Status::Ok } else { Status::Off }),
        if n.up { speed } else { speed.otherwise("Not connected", "Only known while connected.") },
    ];
    if a.kind == "ethernet" {
        rows.push(Row::new("Fastest supported speed", a.max_bps.map(bits_per_sec)).missing("The driver does not list its speeds."));
        rows.push(Row::new("Speed & Duplex setting", &d.speed_setting).hint("The value chosen in the adapter's driver settings."));
    }
    if a.kind == "wifi" {
        let g = |k: &str, f: &dyn Fn(&Link) -> Option<String>| {
            let r = Row::new(k, w.and_then(f));
            if w.is_some_and(|w| w.blocked) {
                r.missing("Windows hides Wi-Fi details while location access for desktop apps is off (Settings > Privacy & security > Location).")
            } else if n.up {
                r
            } else {
                r.otherwise("Not connected", "Only known while connected to Wi-Fi.")
            }
        };
        let mut name = g("Network name", &|w| w.ssid.clone());
        if w.is_some_and(|w| w.ssid.is_some()) {
            name = name.sens(Sens::Ssid);
        }
        rows.extend([
            name,
            g("Protocol", &|w| w.protocol.map(str::to_string)),
            g("Band", &|w| w.band.map(str::to_string)),
            g("Channel", &|w| w.channel.map(|c| c.to_string())),
            g("Signal", &|w| Some(match w.rssi_dbm { Some(r) => format!("{}% ({r} dBm)", w.signal_pct?), None => format!("{}%", w.signal_pct?) })),
            g("Receive / transmit rate", &|w| Some(format!("{:.0} / {:.0} Mbps", w.rx_mbps?, w.tx_mbps?))),
            g("Security", &|w| w.security.map(str::to_string)),
        ]);
    }
    let list = |v: &[String]| Some(v.join(", ")).filter(|s| !s.is_empty());
    let address = |k: &str, v: &[String], none: &str| {
        let r = Row::new(k, list(v)).sens(Sens::Ip).mono();
        if n.up { r.otherwise("None", none) } else { r.otherwise("Not connected", "Assigned once this adapter is connected.") }
    };
    rows.extend([
        address("IPv4 address", &n.ipv4, "Nothing has given this adapter an IPv4 address."),
        address("IPv6 address", &n.ipv6, "The router or internet provider does not hand out IPv6 addresses here. IPv4 does the work."),
        address("Gateway", &n.gateways, "This adapter has no route to other networks."),
        address("DNS servers", &n.dns, "This adapter has no DNS server of its own."),
        Row::new("Address assignment", if n.dhcp { "Automatic (DHCP)" } else { "Manual or link-local" }),
        Row::new("MTU", n.mtu.map(|m| format!("{m} bytes"))),
        Row::new("MAC address", &n.mac).sens(Sens::Mac).mono(),
        Row::new("Data received", bytes(n.received)).live(format!("net:{}:rx", n.index)).note("Since Windows started."),
        Row::new("Data sent", bytes(n.sent)).live(format!("net:{}:tx", n.index)).note("Since Windows started."),
        Row::new("Packet errors", crate::util::commas(n.errors)).status(if n.errors > 0 { Status::Warn } else { Status::Ok }),
        Row::new("Driver version", dev.and_then(|d| d.driver_version.clone())).mono(),
        Row::new("Driver date", dev.and_then(|d| d.driver_date_text())),
        Row::new("Driver provider", dev.and_then(|d| d.driver_provider.clone())),
    ]);
    let s = Section::new(&a.name, rows).sub(format!(
        "{kind} · {}",
        match a.link_bps {
            Some(b) => bits_per_sec(b),
            None => state.into(),
        }
    ));
    if a.physical && a.kind != "bluetooth" && n.up { s } else { s.folded() }
}
