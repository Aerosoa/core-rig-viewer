use super::{cpu::NO_CORE_TEMP, Shared};
use crate::facts::{Battery, Fan, Power, Sensor};
use crate::model::{Output, Raw, Row, Section, Status};
use crate::util::duration;
use crate::win::gfx::Kernel;
use crate::win::reg::{self, Root};
use crate::win::{battery, disk, nvml, pdh, power, wmi};
use serde_json::json;

pub fn collect(shared: &Shared) -> Output<Power> {
    let mut raw = Raw::default();
    let ac = power::on_ac();
    let plan = power::plan(ac != Some(false)).unwrap_or_default();
    let mode = power::mode();
    let batteries = battery::list();
    raw.put("Active power plan", &plan);
    raw.put("Power mode", json!({ "mode": mode, "on_ac": ac }));
    raw.put("Battery driver", if batteries.is_empty() { json!({ "unavailable": "No battery in this PC." }) } else { json!(batteries) });
    let _ = wmi::fetch(&mut raw, r"root\wmi", "SELECT * FROM MSAcpi_ThermalZoneTemperature");
    let _ = wmi::fetch(&mut raw, r"root\cimv2", "SELECT * FROM Win32_Fan");

    let zones = zones();
    let limit = pdh::once(r"\Processor Information(_Total)\% Performance Limit").first().map(|v| v.1.round() as u32);
    raw.put("Performance counters", json!({
        "thermal_zones": zones.iter().map(|z| json!({ "zone": z.0, "celsius": z.1 })).collect::<Vec<_>>(),
        "cpu_performance_limit_percent": limit,
    }));

    let mut sensors: Vec<Sensor> = vec![];
    let mut fans: Vec<Fan> = vec![];
    let nv = nvml::get();
    let stat = nv.map(|n| n.statics()).unwrap_or_default();
    let live = nv.map(|n| n.live()).unwrap_or_default();
    for a in shared.adapters().iter().filter(|a| !a.software) {
        let n = super::gpu::nvml_for(a, &stat);
        let l = n.as_ref().and_then(|n| live.get(n.index));
        let perf = Kernel::open(a.raw_luid).and_then(|k| k.perf()).unwrap_or_default();
        let t = l.and_then(|l| l.temp).map(|t| t as f64).or((perf.temperature_dc > 0).then_some(perf.temperature_dc as f64 / 10.0));
        if let Some(celsius) = t {
            sensors.push(Sensor {
                name: a.name.clone(),
                source: "Graphics driver".into(),
                celsius,
                warn: n.as_ref().and_then(|n| n.temp_max).map(|t| t as f64),
                live: Some(format!("gpu:{}:temp", a.luid)),
            });
        }
        let percent = l.and_then(|l| l.fan);
        let rpm = l.and_then(|l| l.fan_rpm).or(Some(perf.fan_rpm).filter(|&r| r > 0));
        if percent.is_some() || rpm.is_some() {
            fans.push(Fan { name: format!("{} fan", a.name), rpm, percent });
        }
    }
    for i in 0..16 {
        let Some(h) = disk::nvme_health(i) else { continue };
        let id = disk::nvme_identity(i);
        sensors.push(Sensor {
            name: id.as_ref().map(|i| i.model.clone()).unwrap_or_else(|| format!("Drive {i}")),
            source: "SSD".into(),
            celsius: h.temperature_c as f64,
            warn: id.and_then(|i| i.warning_temp_c).map(|t| t as f64),
            live: Some(format!("drive:{i}:temp")),
        });
    }
    for (name, c) in &zones {
        sensors.push(Sensor { name: format!("Motherboard zone {name}"), source: "BIOS (ACPI)".into(), celsius: *c, warn: None, live: None });
    }

    let b = batteries.first();
    let health = b.and_then(|b| Some((b.full_mwh? as f64 / b.design_mwh? as f64 * 100.0).round() as u32)).map(|h| h.min(100));
    let f = Power {
        plan: plan.name.clone(),
        plan_kind: power::kind(&plan.guid).into(),
        plan_guid: Some(plan.guid.clone()).filter(|g| !g.is_empty()),
        // Windows keeps a slider position under every plan, but only applies it to Balanced
        mode: mode.clone().filter(|_| power::kind(&plan.guid) == "balanced"),
        on_ac: ac,
        cpu_min: plan.cpu_min_pct,
        cpu_max: plan.cpu_max_pct,
        battery: b.map(|b| Battery {
            percent: b.now_mwh.zip(b.full_mwh).map(|(n, f)| (n as f64 / f as f64 * 100.0).round() as u32),
            design_mwh: b.design_mwh.filter(|_| !b.relative_units),
            full_mwh: b.full_mwh.filter(|_| !b.relative_units),
            health,
            cycles: b.cycles,
            chemistry: b.chemistry.clone(),
        }),
        sensors,
        fans,
        cpu_limit_percent: limit,
    };

    let after = |s: Option<u32>| s.map(|s| if s == 0 { "Never".into() } else { format!("After {}", duration(s as u64)) });
    let balanced = f.plan_kind == "balanced";
    let mut sections = vec![Section::new(
        "Power plan",
        vec![
            Row::new("Active plan", &f.plan),
            match (&mode, balanced) {
                (Some(m), true) => Row::new("Power mode", m),
                _ => Row::new("Power mode", format!("Set by the {} plan", f.plan.as_deref().unwrap_or("active")))
                    .note("The Power mode slider in Settings only applies to the Balanced plan."),
            },
            Row::new("Power source", ac.map(|a| if a { "Plugged in" } else { "Battery" })),
            Row::new("Minimum processor state", plan.cpu_min_pct.map(|v| format!("{v}%"))),
            Row::new("Maximum processor state", plan.cpu_max_pct.map(|v| format!("{v}%")))
                .status(if plan.cpu_max_pct.is_some_and(|v| v < 100) { Status::Warn } else { Status::Ok }),
            Row::new("Cooling policy", plan.cooling_active.map(|a| if a { "Active (fans first)" } else { "Passive (slow down first)" })),
            Row::new("Turn off display", after(plan.display_off_s)),
            Row::new("Sleep", after(plan.sleep_after_s)),
            Row::new("Hibernate", after(plan.hibernate_after_s)),
            Row::new("PCI Express power saving", plan.pcie_aspm.map(|v| match v { 0 => "Off", 1 => "Moderate", 2 => "Maximum", _ => "Custom" })),
            Row::new("USB selective suspend", plan.usb_selective_suspend.map(|v| if v { "On" } else { "Off" })),
            Row::flag("Hibernation available", hibernation(), "Yes", "No", true),
        ],
    )];

    let mut temp_rows = vec![Row::na("Processor cores", NO_CORE_TEMP)];
    for s in &f.sensors {
        let st = match s.warn {
            Some(w) if s.celsius >= w => Status::Bad,
            Some(w) if s.celsius >= w - 8.0 => Status::Warn,
            _ => Status::Ok,
        };
        let mut r = Row::new(&s.name, format!("{:.0} °C", s.celsius)).status(st).note(match (s.source.as_str(), s.warn) {
            ("BIOS (ACPI)", _) => "Reported by the BIOS. On many desktop boards this is a fixed or slow-moving value, so do not read it as the processor temperature.".to_string(),
            (src, Some(w)) => format!("{src} sensor. Its own limit is {w:.0} °C."),
            (src, None) => format!("{src} sensor."),
        });
        if let Some(l) = &s.live {
            r = r.live(l.clone());
        }
        temp_rows.push(r);
    }
    sections.push(Section::new("Temperatures", temp_rows));

    let mut fan_rows: Vec<Row> = f
        .fans
        .iter()
        .map(|x| {
            Row::new(&x.name, match (x.rpm, x.percent) {
                (Some(0), _) | (None, Some(0)) => "Stopped (cool enough)".to_string(),
                (Some(r), Some(p)) => format!("{r} RPM ({p}%)"),
                (Some(r), None) => format!("{r} RPM"),
                (None, Some(p)) => format!("{p}%"),
                _ => "Unknown".into(),
            })
            .live(format!("fan:{}", x.name))
        })
        .collect();
    fan_rows.push(Row::na("Processor and case fans", "These are wired to a sensor chip on the motherboard that Windows has no driver for. The BIOS hardware monitor or the board maker's own app can show them."));
    sections.push(Section::new("Fans", fan_rows));

    let reasons = live.iter().flat_map(|l| l.limits.iter()).copied().filter(|l| *l != "Power limit").collect::<Vec<_>>();
    sections.push(Section::new(
        "Throttling",
        vec![
            Row::new("Processor performance limit", limit.map(|l| if l >= 100 { "None (100%)".to_string() } else { format!("Limited to {l}%") }))
                .status(if limit.is_some_and(|l| l < 100) { Status::Warn } else { Status::Ok })
                .live("cpu_limit")
                .hint("Drops below 100% when firmware or Windows holds the processor back because of heat or power."),
            Row::new("Graphics slowdown", (!live.is_empty()).then(|| if reasons.is_empty() { "None".to_string() } else { reasons.join(", ") }))
                .status(if reasons.is_empty() { Status::Ok } else { Status::Warn })
                .live("gpu_limits")
                .missing("Only NVIDIA drivers report this."),
        ],
    ));

    sections.push(match (b, &f.battery) {
        (Some(b), Some(fb)) => Section::new(
            "Battery",
            vec![
                Row::new("Charge", fb.percent.map(|p| format!("{p}%{}", if b.charging { " (charging)" } else { "" }))),
                Row::new("Health", health.map(|h| format!("{h}% of original capacity"))).status(match health {
                    Some(..=59) => Status::Bad,
                    Some(60..=79) => Status::Warn,
                    _ => Status::Ok,
                }),
                Row::new("Design capacity", fb.design_mwh.map(|v| format!("{:.1} Wh", v as f64 / 1000.0))),
                Row::new("Full charge capacity", fb.full_mwh.map(|v| format!("{:.1} Wh", v as f64 / 1000.0))),
                Row::new("Charge cycles", b.cycles),
                Row::new("Chemistry", &b.chemistry),
                Row::new("Voltage", b.voltage_mv.map(|v| format!("{:.2} V", v as f64 / 1000.0))),
                Row::new("Power flow", b.rate_mw.map(|r| format!("{:.1} W {}", r.unsigned_abs() as f64 / 1000.0, if r < 0 { "out" } else { "in" }))),
            ],
        ),
        _ => Section::new("Battery", vec![Row::new("Battery", "None installed").status(Status::Off).note("Normal for a desktop PC.")]),
    });
    Output { sections, facts: f, raw }
}

/// (zone name, Celsius) from the ACPI zones Windows exposes without elevation.
fn zones() -> Vec<(String, f64)> {
    pdh::once(r"\Thermal Zone Information(*)\High Precision Temperature")
        .into_iter()
        .filter(|(n, k)| !n.eq_ignore_ascii_case("_Total") && *k > 2732.0)
        .map(|(n, k)| (n.rsplit('.').next().unwrap_or(&n).to_ascii_uppercase(), ((k / 10.0 - 273.15) * 10.0).round() / 10.0))
        .filter(|(_, c)| *c < 130.0)
        .collect()
}

fn hibernation() -> Option<bool> {
    // Absent means Windows is using its default, which is on where the hardware supports it
    let k = r"SYSTEM\CurrentControlSet\Control\Power";
    reg::dword(Root::Machine, k, "HibernateEnabled").or_else(|| reg::dword(Root::Machine, k, "HibernateEnabledDefault")).map(|v| v == 1)
}
