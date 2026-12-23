use super::Shared;
use crate::facts::{Display, Displays};
use crate::model::{Output, Raw, Row, Section, Sens, Status};
use crate::util::hz;
use crate::win::display::{self, Monitor};

pub fn collect(shared: &Shared) -> Output<Displays> {
    let mut raw = Raw::default();
    let mut mons = display::monitors();
    mons.sort_by_key(|m| (!m.primary, m.x, m.y));
    let mut f = Displays::default();
    let mut sections = vec![];
    for (i, m) in mons.iter().enumerate() {
        let gpu = shared.adapters().iter().find(|a| a.luid == m.adapter_luid).map(|a| a.name.clone());
        let d = fact(m, gpu, i);
        raw.put(format!("Display configuration : {}", d.name), m);
        sections.push(section(&d, m, i));
        f.list.push(d);
    }
    if sections.is_empty() {
        sections.push(Section::new("Displays", vec![Row::new("Active displays", "None").status(Status::Off).note("Windows reports no active display.")]));
    }
    Output { sections, facts: f, raw }
}

/// (native resolution, highest refresh at the current resolution)
fn limits(m: &Monitor) -> (Option<(u32, u32)>, Option<f64>) {
    let native = m
        .edid
        .as_ref()
        .and_then(|e| e.native)
        .map(|t| (t.width, t.height))
        // Without an EDID the largest mode Windows offers is the best evidence
        .or_else(|| m.modes.iter().max_by_key(|x| x.width * x.height).map(|x| (x.width, x.height)));
    let (w, h) = if m.rotation % 180 == 90 { (m.height, m.width) } else { (m.width, m.height) };
    let from_modes = m
        .modes
        .iter()
        .filter(|x| (x.width, x.height) == (m.width, m.height) || (x.width, x.height) == (w, h))
        .map(|x| x.hz)
        .max()
        .map(|v| v as f64);
    // Windows rounds 143.996 down to 143 or 144; never report less than what is running
    let best = from_modes.map(|v| if v + 1.0 >= m.hz && v < m.hz { m.hz } else { v });
    (native, best)
}

fn fact(m: &Monitor, gpu: Option<String>, i: usize) -> Display {
    let (native, max_hz) = limits(m);
    let e = m.edid.as_ref();
    Display {
        name: m.name.clone().or_else(|| e.and_then(|e| e.name.clone())).unwrap_or_else(|| {
            if m.internal { "Built-in display".into() } else { format!("Display {}", i + 1) }
        }),
        maker: e.map(|e| display::maker(&e.maker_id).map(str::to_string).unwrap_or_else(|| e.maker_id.clone())),
        gpu,
        gpu_luid: m.adapter_luid.clone(),
        connection: m.connection.into(),
        primary: m.primary,
        internal: m.internal,
        width: m.width,
        height: m.height,
        native_width: native.map(|n| n.0),
        native_height: native.map(|n| n.1),
        hz: (m.hz * 1000.0).round() / 1000.0,
        max_hz,
        hdr_supported: m.color.as_ref().map(|c| c.hdr_supported),
        hdr_on: m.color.as_ref().map(|c| c.hdr_on),
        bits: m.color.as_ref().map(|c| c.bits_per_channel).filter(|&b| b > 0),
        scale: m.dpi.map(|d| (d as f64 / 96.0 * 100.0).round() as u32),
        rotation: m.rotation,
        inches: e.and_then(|e| e.inches()),
        x: m.x,
        y: m.y,
    }
}

fn section(d: &Display, m: &Monitor, i: usize) -> Section {
    let e = m.edid.as_ref();
    let native = d.native_width.zip(d.native_height);
    let rotated = d.rotation % 180 == 90;
    let at_native = native.map(|(w, h)| if rotated { (d.height, d.width) == (w, h) } else { (d.width, d.height) == (w, h) });
    let full_hz = d.max_hz.map(|m| d.hz + 1.5 >= m);
    let ppi = d.inches.zip(native).map(|(i, (w, h))| format!("{:.0} pixels per inch", ((w * w + h * h) as f64).sqrt() / i));
    let vrr = e.and_then(|e| e.freesync_range_hz.or(e.hdmi_vrr_range_hz)).map(|(a, b)| format!("{a} to {b} Hz"));
    let on = |ok: Option<bool>| if ok == Some(false) { Status::Warn } else { Status::Ok };
    let c = m.color.as_ref();
    Section::new(
        &d.name,
        vec![
            Row::new("Maker", &d.maker).hint("From the three-letter maker code in the monitor's own data."),
            Row::new("Connection", &d.connection),
            Row::new("Connected to", &d.gpu),
            Row::new("Resolution", format!("{} × {}", d.width, d.height)).status(on(at_native)),
            Row::new("Native resolution", native.map(|(w, h)| format!("{w} × {h}"))),
            Row::new("Refresh rate", hz(d.hz)).status(on(full_hz)),
            Row::new("Highest refresh rate", d.max_hz.map(hz)).hint(format!("The most Windows offers at {} × {} over this cable.", d.width, d.height)),
            Row::new("HDR", match (d.hdr_supported, d.hdr_on) {
                (Some(true), Some(true)) => Some("On"),
                (Some(true), _) => Some("Supported, turned off"),
                (Some(false), _) => Some("Not supported"),
                _ => None,
            })
            .status(if d.hdr_on == Some(true) { Status::Ok } else { Status::Off }),
            Row::new("Color depth", d.bits.map(|b| format!("{b}-bit per channel"))),
            Row::new("Color format", c.map(|c| c.encoding)),
            Row::new("Scaling", d.scale.map(|s| format!("{s}%"))),
            Row::new("Orientation", match d.rotation {
                90 => "Portrait",
                180 => "Landscape (flipped)",
                270 => "Portrait (flipped)",
                _ if d.height > d.width => "Portrait",
                _ => "Landscape",
            }),
            Row::new("Main display", d.primary),
            Row::new("Screen size", d.inches.map(|i| format!("{i:.1} inches"))).hint(ppi.unwrap_or_default()),
            Row::new("Adaptive sync range", vrr).missing("The monitor's data does not announce a FreeSync or HDMI VRR range."),
            Row::new("Vertical frequency range", e.and_then(|e| e.vertical_range_hz).map(|(a, b)| format!("{a} to {b} Hz"))),
            Row::new("Pixel clock", Some(m.pixel_clock_mhz).filter(|&p| p > 0.0).map(|p| format!("{p:.2} MHz"))),
            Row::new("Peak brightness", e.and_then(|e| e.max_luminance_nits).map(|n| format!("{n} nits"))).missing("Only HDR monitors announce this."),
            Row::new("Made", e.and_then(|e| e.year).map(|y| match e.and_then(|e| e.week) { Some(w) => format!("{y}, week {w}"), None => y.to_string() })),
            Row::new("EDID version", e.map(|e| e.version.clone())),
            Row::new("Product code", e.map(|e| format!("{}{}", e.maker_id, e.product))).mono(),
            Row::new("Serial number", e.and_then(|e| e.serial_text.clone().or_else(|| e.serial_number.map(|n| n.to_string())))).sens(Sens::Serial).mono(),
        ],
    )
    .sub(format!("Display {}{} · {} × {} · {}", i + 1, if d.primary { " · main" } else { "" }, d.width, d.height, hz(d.hz)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::display::Mode;

    fn mon(hz: f64, modes: &[(u32, u32, u32)]) -> Monitor {
        Monitor {
            width: 1920,
            height: 1080,
            hz,
            modes: modes.iter().map(|&(width, height, hz)| Mode { width, height, hz }).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn finds_the_highest_refresh_at_this_resolution() {
        let m = mon(60.0, &[(1920, 1080, 60), (1920, 1080, 144), (1280, 720, 240)]);
        assert_eq!(limits(&m).1, Some(144.0));
        let m = mon(143.996, &[(1920, 1080, 60), (1920, 1080, 143)]);
        assert_eq!(limits(&m).1, Some(143.996));
    }
}
