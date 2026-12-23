use super::Shared;
use crate::facts::{Peripheral, Peripherals};
use crate::model::{Output, Raw, Row, Section, Sens, Status};
use crate::util::commas;
use crate::win::pnp::Device;
use crate::win::usb::{self, Map, Port};
use crate::win::{audio, bluetooth, input};
use serde_json::json;
use std::collections::BTreeSet;

/// Container shared by everything built into the PC itself.
const THIS_PC: &str = "{00000000-0000-0000-ffff-ffffffffffff}";

pub fn collect(shared: &Shared) -> Output<Peripherals> {
    let mut raw = Raw::default();
    let devs = shared.devices();
    let ends = audio::endpoints();
    let hid = input::devices();
    let pads = input::xinput();
    let map = usb::map();
    let radio = bluetooth::radio();
    let paired = bluetooth::paired();
    raw.put("Audio endpoints", &ends);
    raw.put("Raw input devices", &hid);
    raw.put("XInput controllers", &pads);
    raw.put("USB port map", &map);
    raw.put("Bluetooth radio", radio.as_ref().map(|r| json!(r)).unwrap_or(json!({ "unavailable": "No Bluetooth radio is switched on." })));
    raw.put("Bluetooth paired devices", &paired);
    let wanted = ["AudioEndpoint", "MEDIA", "Keyboard", "Mouse", "Camera", "Image", "Bluetooth", "HIDClass", "USB", "XnaComposite", "XboxComposite"];
    raw.put("Plug and Play devices", devs.iter().filter(|d| wanted.iter().any(|w| d.class.eq_ignore_ascii_case(w))).collect::<Vec<_>>());

    let mut f = Peripherals::default();
    let mut sections = vec![];

    // ---- sound
    for e in &ends {
        let drv = e.adapter.as_deref().and_then(|a| devs.iter().find(|d| d.class.eq_ignore_ascii_case("MEDIA") && d.name == a));
        let role = match (e.default, e.default_communications) {
            (true, true) => "Default for sound and calls",
            (true, false) => "Default for sound",
            (false, true) => "Default for calls",
            _ => "Available",
        };
        let format = e.sample_rate.map(|r| match e.bits {
            Some(b) => format!("{b}-bit, {} Hz", commas(r as u64)),
            None => format!("{} Hz", commas(r as u64)),
        });
        let s = Section::new(
            &e.name,
            vec![
                Row::new("Role", role).status(if e.default || e.default_communications { Status::Ok } else { Status::Off }),
                Row::new("Direction", if e.output { "Output" } else { "Input" }),
                Row::new("Format", format.clone()).hint("What Windows mixes sound at. Change it in Sound settings > the device > Format."),
                Row::new("Channels", e.channels.map(|c| match c {
                    1 => "Mono".to_string(),
                    2 => "Stereo".into(),
                    6 => "5.1 surround".into(),
                    8 => "7.1 surround".into(),
                    n => format!("{n} channels"),
                })),
                Row::new("Volume", e.volume_pct.map(|v| if e.muted == Some(true) { format!("{v}% (muted)") } else { format!("{v}%") })),
                Row::new("Sound hardware", &e.adapter),
                Row::new("Driver version", drv.and_then(|d| d.driver_version.clone())).mono(),
                Row::new("Driver date", drv.and_then(|d| d.driver_date_text())),
                Row::new("Driver provider", drv.and_then(|d| d.driver_provider.clone())),
            ],
        )
        .sub(format!("{} · {role}", if e.output { "Sound output" } else { "Sound input" }));
        sections.push(if e.default { s } else { s.folded() });
        f.items.push(Peripheral {
            kind: if e.output { "output" } else { "input" }.into(),
            name: e.name.clone(),
            detail: format,
            active: e.default,
        });
    }
    if ends.is_empty() {
        sections.push(Section::new("Sound", vec![Row::new("Audio devices", "None").status(Status::Off).note("Windows lists no active audio device.")]));
    }

    // ---- keyboards, mice, controllers: one entry per physical product
    let mut products: Vec<(String, &Device, BTreeSet<&str>, Option<u32>)> = vec![];
    for h in &hid {
        let Some(d) = devs.iter().find(|d| d.id.eq_ignore_ascii_case(&h.id)) else { continue };
        let key = group(d);
        match products.iter_mut().find(|p| p.0 == key) {
            Some(p) => {
                p.2.insert(h.kind);
                p.3 = p.3.max(h.buttons);
            }
            None => products.push((key, d, BTreeSet::from([h.kind]), h.buttons)),
        }
    }
    let mut keys = vec![];
    let mut games = vec![];
    for (_, d, kinds, buttons) in &products {
        let p = product(devs, d);
        let port = p.port(&map);
        // Gaming mice add a keyboard interface for macros and keyboards a pointer for media keys,
        // so the product's own name decides which one it is when it reports both.
        let kind = main_kind(&p.name, kinds);
        let extra: Vec<&str> = kinds.iter().copied().filter(|k| *k != kind).collect();
        let mut v = vec![label(kind).to_string(), p.link().to_string()];
        if let (Some(b), "mouse") = (buttons, kind) {
            v.push(format!("{b} buttons"));
        }
        let mut note = p.id_text();
        if let Some(pt) = port {
            note = format!("{note} · {}", pt.speed);
        }
        if !extra.is_empty() {
            note = format!("{note} · also reports as {}", extra.iter().map(|k| label(k).to_lowercase()).collect::<Vec<_>>().join(" and "));
        }
        let row = Row::new(&p.name, v.join(" · ")).note(note);
        f.items.push(Peripheral { kind: kind.into(), name: p.name.clone(), detail: Some(p.link().into()), active: true });
        if kind == "controller" { games.push(row) } else { keys.push(row) }
    }
    if keys.is_empty() {
        keys.push(Row::new("Keyboards and mice", "None").status(Status::Off).note("Windows lists no keyboard or mouse."));
    }
    sections.push(Section::new("Keyboards & mice", keys));

    for p in &pads {
        let how = if p.wireless { "wireless" } else { "wired" };
        games.push(
            Row::new(format!("Xbox-compatible {} {}", p.kind.to_lowercase(), p.slot), format!("Connected, {how}")).status(Status::Ok).note(
                p.battery.map(|b| format!("Battery: {b}.")).unwrap_or_else(|| "Answers the XInput interface that games use.".into()),
            ),
        );
        if !f.items.iter().any(|i| i.kind == "controller") {
            f.items.push(Peripheral { kind: "controller".into(), name: format!("Xbox-compatible {}", p.kind.to_lowercase()), detail: None, active: true });
        }
    }
    if games.is_empty() {
        games.push(Row::new("Game controllers", "None connected").status(Status::Off).note("Plug one in or pair it, then press Re-scan."));
    }
    sections.push(Section::new("Game controllers", games));

    // ---- cameras
    let mut cams: Vec<Row> = devs
        .iter()
        .filter(|d| d.class.eq_ignore_ascii_case("Camera") || d.service.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("usbvideo")))
        .map(|d| {
            let p = product(devs, d);
            f.items.push(Peripheral { kind: "camera".into(), name: d.name.clone(), detail: Some(p.link().into()), active: true });
            Row::new(&d.name, p.link()).status(Status::Ok).note(p.id_text())
        })
        .collect();
    if cams.is_empty() {
        cams.push(Row::new("Cameras", "None connected").status(Status::Off));
    }
    sections.push(Section::new("Cameras", cams));

    // ---- Bluetooth
    let mut bt = match &radio {
        Some(r) => vec![
            Row::new("Adapter", devs.iter().find(|d| d.class.eq_ignore_ascii_case("Bluetooth") && (d.id.starts_with(r"USB\") || d.id.starts_with(r"PCI\"))).map(|d| d.best_name().to_string())),
            Row::new("Bluetooth version", &r.version),
            Row::new("Radio maker", r.maker),
            Row::new("Radio address", &r.address).sens(Sens::Mac).mono(),
        ],
        None => vec![Row::new("Adapter", "None, or switched off").status(Status::Off)],
    };
    for p in &paired {
        bt.push(
            Row::new(p.kind, format!("{} · {}", p.name, if p.connected { "Connected" } else { "Paired, not connected" }))
                .status(if p.connected { Status::Ok } else { Status::Off }),
        );
        f.items.push(Peripheral { kind: "bluetooth".into(), name: p.name.clone(), detail: Some(p.kind.into()), active: p.connected });
    }
    if radio.is_some() && paired.is_empty() {
        bt.push(Row::new("Paired devices", "None").status(Status::Off));
    }
    sections.push(Section::new("Bluetooth", bt));

    // ---- USB
    let hosts: Vec<Row> = devs
        .iter()
        .filter(|d| d.class.eq_ignore_ascii_case("USB") && d.id.starts_with(r"PCI\"))
        .map(|d| Row::new("Controller", &d.name).note(format!("Driver {} from {}.", d.driver_version.as_deref().unwrap_or("unknown"), d.driver_provider.as_deref().unwrap_or("an unknown provider"))))
        .collect();
    let mut rows = hosts;
    rows.push(Row::new("Hubs and ports", format!("{} hub{}, {} ports, {} in use", map.hubs, if map.hubs == 1 { "" } else { "s" }, map.ports, map.used.len())).note(
        "Counts every port the USB controller drives, including ones the board maker left unconnected. A blue USB 3 socket counts as two.",
    ));
    for p in &map.used {
        let d = p.driver_key.as_deref().and_then(|k| devs.iter().find(|d| d.driver_key.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(k))));
        let name = d.map(|d| d.best_name().to_string()).unwrap_or_else(|| format!("USB device {:04X}:{:04X}", p.vendor_id, p.product_id));
        let who = usb::vendor(p.vendor_id).map(|v| format!("{v} · ")).unwrap_or_default();
        let mut note = format!("{who}VID {:04X}, PID {:04X} · port {} · USB {} device", p.vendor_id, p.product_id, p.port, p.usb_version);
        if p.slower_than_device {
            note.push_str(". It supports USB 3 but is running at USB 2 speed: use a USB 3 port or a better cable.");
            f.slow_usb.push(name.clone());
        }
        rows.push(Row::new(&name, p.speed).status(if p.slower_than_device { Status::Warn } else { Status::Ok }).note(note));
        f.items.push(Peripheral { kind: "usb".into(), name, detail: Some(p.speed.into()), active: true });
    }
    sections.push(Section::new("USB", rows));
    Output { sections, facts: f, raw }
}

fn label(kind: &str) -> &'static str {
    match kind {
        "mouse" => "Mouse",
        "keyboard" => "Keyboard",
        _ => "Game controller",
    }
}

fn main_kind(name: &str, kinds: &BTreeSet<&'static str>) -> &'static str {
    let n = name.to_ascii_lowercase();
    let has = |k: &str| kinds.contains(k);
    if has("controller") && !has("mouse") {
        "controller"
    } else if has("keyboard") && (n.contains("keyboard") || n.contains("kbd") || !has("mouse")) {
        "keyboard"
    } else if has("mouse") {
        "mouse"
    } else {
        kinds.first().copied().unwrap_or("keyboard")
    }
}

fn group(d: &Device) -> String {
    match &d.container {
        Some(c) if c != THIS_PC => c.clone(),
        _ => d.id.clone(),
    }
}

struct Product<'a> {
    name: String,
    /// The device at the top of the product's tree, usually the USB device itself.
    top: &'a Device,
}

impl Product<'_> {
    fn link(&self) -> &'static str {
        let id = self.top.id.to_ascii_uppercase();
        if id.starts_with(r"USB\") {
            "USB"
        } else if id.starts_with("BTH") || self.top.class.eq_ignore_ascii_case("Bluetooth") {
            "Bluetooth"
        } else if id.starts_with(r"ACPI\") {
            "Built in (PS/2)"
        } else if id.starts_with(r"HID\VID") {
            "USB"
        } else {
            "Built in"
        }
    }
    fn port<'m>(&self, m: &'m Map) -> Option<&'m Port> {
        let k = self.top.driver_key.as_deref()?;
        m.used.iter().find(|p| p.driver_key.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(k)))
    }
    fn id_text(&self) -> String {
        match self.top.vid_pid() {
            Some((v, p)) => {
                let who = u16::from_str_radix(&v, 16).ok().and_then(usb::vendor).map(|w| format!("{w} · ")).unwrap_or_default();
                format!("{who}VID {v}, PID {p}")
            }
            None => self.top.manufacturer.clone().unwrap_or_else(|| "Standard device".into()),
        }
    }
}

/// Names a device by the product it belongs to instead of "HID Keyboard Device".
fn product<'a>(devs: &'a [Device], d: &'a Device) -> Product<'a> {
    let same: Vec<&Device> = match &d.container {
        Some(c) if c != THIS_PC => devs.iter().filter(|x| x.container.as_ref() == Some(c)).collect(),
        _ => vec![d],
    };
    let usb = same.iter().find(|x| x.id.starts_with(r"USB\") && !x.id.to_ascii_uppercase().contains("&MI_"));
    let bt = same.iter().find(|x| x.class.eq_ignore_ascii_case("Bluetooth"));
    let top = usb.or(bt).copied().unwrap_or(d);
    Product { name: top.best_name().split_whitespace().collect::<Vec<_>>().join(" "), top }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_products_not_interfaces() {
        let dev = |id: &str, name: &str, rep: Option<&str>| Device {
            id: id.into(),
            name: name.into(),
            reported_name: rep.map(str::to_string),
            container: Some("{a}".into()),
            ..Default::default()
        };
        let l = [
            dev(r"HID\VID_258A&PID_2022&MI_01&COL03\7", "HID Keyboard Device", None),
            dev(r"USB\VID_258A&PID_2022&MI_01\6", "USB Input Device", Some("iface")),
            dev(r"USB\VID_258A&PID_2022\000", "USB Composite Device", Some("Wireless  Gaming Mouse")),
        ];
        let p = product(&l, &l[0]);
        assert_eq!(p.name, "Wireless Gaming Mouse");
        assert_eq!(p.link(), "USB");
        assert_eq!(main_kind(&p.name, &BTreeSet::from(["mouse", "keyboard"])), "mouse");
        assert_eq!(main_kind("SEMICO USB Keyboard", &BTreeSet::from(["mouse", "keyboard"])), "keyboard");
        assert_eq!(main_kind("Thing", &BTreeSet::from(["keyboard"])), "keyboard");
    }
}
