use super::Shared;
use crate::facts::{Gpu, Gpus, PcieLink};
use crate::model::{Output, Raw, Row, Section, Status};
use crate::util::{bytes, Date};
use crate::win::gfx::{self, Adapter, Kernel, Probe};
use crate::win::nvml::{self, StaticGpu};
use crate::win::{display, pnp};
use serde_json::json;

pub fn collect(shared: &Shared) -> Output<Gpus> {
    let mut raw = Raw::default();
    // The API probe is the slowest part, so it runs alongside everything else.
    let probe_thread = std::thread::spawn(gfx::probe);
    let adapters: Vec<&Adapter> = shared.adapters().iter().filter(|a| !a.software).collect();
    let nv = nvml::get();
    let nv_static = nv.map(|n| n.statics()).unwrap_or_default();
    let monitors = display::monitors();
    raw.put("DXGI adapters", shared.adapters());
    raw.put(
        "NVIDIA NVML",
        match nv {
            Some(n) => json!({ "driver": n.driver_version(), "cuda": n.cuda_version(), "devices": nv_static, "live": n.live() }),
            None => json!({ "unavailable": "No NVIDIA driver library on this PC." }),
        },
    );
    let mut used_pnp: Vec<&str> = vec![];
    let mut list = vec![];
    for a in &adapters {
        let dev = shared.devices().iter().find(|d| d.class == "Display" && same_pci(d, a) && !used_pnp.contains(&d.id.as_str()));
        if let Some(d) = dev {
            used_pnp.push(&d.id);
        }
        let n = nvml_for(a, &nv_static);
        let kernel = Kernel::open(a.raw_luid);
        let shows: Vec<String> = monitors
            .iter()
            .filter(|m| m.adapter_luid == a.luid)
            .map(|m| m.name.clone().unwrap_or_else(|| "Display".into()))
            .collect();
        raw.put(format!("WDDM kernel : {}", a.name), kernel.as_ref().map(|k| json!({
            "wddm": k.wddm(), "hardware_scheduling": k.hags().map(|(s, e)| json!({ "supported": s, "enabled": e })),
            "performance": k.perf(), "limits": k.caps(),
        })));
        if let Some(d) = dev {
            raw.put(format!("Plug and Play : {}", a.name), d);
        }
        list.push((*a, dev, n, kernel, shows));
    }
    let probe = probe_thread.join().unwrap_or_else(|_| Err("The probe failed.".into()));
    raw.put("Graphics API probe", match &probe {
        Ok(p) => json!(p),
        Err(e) => json!({ "unavailable": e }),
    });

    let mut facts = Gpus::default();
    let mut sections = vec![];
    let many = list.len() > 1;
    for (a, dev, n, kernel, shows) in &list {
        let f = fact(a, *dev, n.as_deref(), kernel.as_ref(), probe.as_ref().ok(), shows);
        sections.extend(rows(&f, a, *dev, n.as_deref(), kernel.as_ref(), &probe, many));
        facts.list.push(f);
    }
    if sections.is_empty() {
        sections.push(Section::new("Graphics", vec![Row::new("Graphics adapter", "None").status(Status::Off).note("Windows reports no hardware graphics adapter.")]));
    }
    Output { sections, facts, raw }
}

fn same_pci(d: &pnp::Device, a: &Adapter) -> bool {
    let id = d.id.to_ascii_uppercase();
    id.contains(&format!("VEN_{:04X}&DEV_{:04X}", a.vendor_id, a.device_id))
        && (a.subsystem_id == 0 || id.contains(&format!("SUBSYS_{:08X}", a.subsystem_id)))
}

/// The NVML entry for a DXGI adapter, matched on PCI ids.
pub fn nvml_for(a: &Adapter, all: &[StaticGpu]) -> Option<Box<StaticGpu>> {
    all.iter()
        .find(|s| s.device_id == (a.device_id << 16 | a.vendor_id) && (s.subsystem_id == a.subsystem_id || a.subsystem_id == 0))
        .cloned()
        .map(Box::new)
}

fn fact(
    a: &Adapter,
    dev: Option<&pnp::Device>,
    n: Option<&StaticGpu>,
    kernel: Option<&Kernel>,
    probe: Option<&Probe>,
    shows: &[String],
) -> Gpu {
    let discrete = a.dedicated_video_memory >= 1 << 30 || n.is_some();
    let vram = n.and_then(|n| n.vram_total).unwrap_or(a.dedicated_video_memory);
    let mut link = dev.and_then(|d| pnp::pcie_link(d.inst));
    if let Some(n) = n {
        let l = link.get_or_insert_with(PcieLink::default);
        // NVML answers for this moment, Plug and Play for the moment the device started.
        l.width = n.link_width.or(l.width);
        l.max_gen = n.card_max_gen.or(l.max_gen);
        l.slot_gen = l.slot_gen.or(n.link_max_gen);
    }
    if let Some(l) = link.as_mut() {
        l.wired_width = gfx::wired_lanes(&a.name);
        let bus = dev.and_then(|d| d.location.as_deref()).and_then(|t| t.strip_prefix("PCI bus ")?.split(',').next()?.parse().ok());
        l.slot_width = l.slot_width.or_else(|| super::board::slot_width_at(bus?));
    }
    let bar = n.and_then(|n| n.bar1_total).or_else(|| dev.and_then(|d| pnp::largest_memory_window(d.inst)));
    let date = dev.and_then(|d| d.driver_day());
    let full = dev.and_then(|d| d.driver_version.clone());
    let hags = kernel.and_then(|k| k.hags());
    Gpu {
        name: a.name.clone(),
        vendor: gfx::vendor(a.vendor_id).into(),
        board_vendor: gfx::board_vendor(a.subsystem_id).map(str::to_string),
        kind: if discrete { "discrete" } else { "integrated" }.into(),
        luid: a.luid.clone(),
        vram,
        driver: match a.vendor_id {
            0x10DE => nvml::get().and_then(|n| n.driver_version()).or_else(|| gfx::nvidia_version(full.as_deref()?)),
            _ => full.clone(),
        },
        driver_full: full,
        driver_date: date.map(|d| d.iso()),
        driver_age_days: date.map(|d: Date| d.age_days()),
        feature_level: probe.and_then(|p| p.d3d12.iter().find(|d| d.luid == a.luid)).map(|d| d.feature_level.clone()),
        hags_supported: hags.map(|h| h.0),
        hags_enabled: hags.map(|h| h.1),
        rebar: bar.filter(|_| discrete && vram > 0).map(|b| b as f64 >= vram as f64 * 0.8),
        bar_bytes: bar,
        link,
        power_limit_w: n.and_then(|n| n.power_limit_w),
        temp_limit_c: n.and_then(|n| n.temp_max).map(|t| t as i64),
        nvml_index: n.map(|n| n.index),
        displays: shows.to_vec(),
    }
}

pub fn link_text(gen: Option<u32>, width: Option<u32>) -> Option<String> {
    match (gen, width) {
        (Some(g), Some(w)) => Some(format!("PCIe {g}.0 x{w}")),
        (Some(g), None) => Some(format!("PCIe {g}.0")),
        (None, Some(w)) => Some(format!("x{w}")),
        _ => None,
    }
}

fn rows(
    f: &Gpu,
    a: &Adapter,
    dev: Option<&pnp::Device>,
    n: Option<&StaticGpu>,
    kernel: Option<&Kernel>,
    probe: &Result<Probe, String>,
    many: bool,
) -> Vec<Section> {
    let t = |s: &str| if many { format!("{} : {s}", f.name) } else { s.to_string() };
    let live = |k: &str| format!("gpu:{}:{k}", a.luid);
    let waiting = "Measured live. Waiting for the first sample.";
    let nv_only = "This vendor's driver does not hand this reading to Windows.";
    let why = |has: bool| if has { waiting } else { nv_only };
    let perf = kernel.and_then(|k| k.perf()).unwrap_or_default();
    let mhz = |v: Option<u32>| v.map(|v| format!("{v} MHz"));
    let watts = |v: Option<f64>| v.map(|v| format!("{v:.0} W"));
    let link = f.link.clone().unwrap_or_default();
    let d3d = probe.as_ref().ok().and_then(|p| p.d3d12.iter().find(|d| d.luid == a.luid));
    let vk = probe.as_ref().ok().and_then(|p| p.vulkan.iter().find(|v| v.vendor_id == a.vendor_id && v.device_id == a.device_id));
    let gl = probe.as_ref().ok().and_then(|p| p.opengl.as_ref());
    let api_missing = probe.as_ref().err().cloned().unwrap_or_else(|| "The driver does not offer this API.".into());

    let mut out = vec![
        Section::new(
            t("Graphics card"),
            vec![
                Row::new("Model", &f.name),
                Row::new("Chip maker", &f.vendor),
                Row::new("Card maker", &f.board_vendor).missing("The card's subsystem vendor id is not a maker CORE knows."),
                Row::new("Type", if f.kind == "discrete" { "Discrete" } else { "Integrated" }),
                Row::new("Architecture", n.and_then(|n| n.architecture)).missing(nv_only),
                Row::new("Shader cores", n.and_then(|n| n.cores).map(|c| crate::util::commas(c as u64))).missing(nv_only),
                Row::new("Video memory", Some(f.vram).filter(|&v| v > 0).map(bytes)),
                Row::new("Memory bus", n.and_then(|n| n.bus_width).map(|w| format!("{w}-bit"))).missing(nv_only),
                Row::new("Shared system memory", bytes(a.shared_system_memory)).note("Regular RAM the GPU may borrow when its own memory is full."),
                Row::new("Maximum graphics clock", mhz(n.and_then(|n| n.max_clock))).missing(nv_only),
                Row::new("Maximum memory clock", mhz(n.and_then(|n| n.max_mem_clock))).missing(nv_only),
                Row::new("Video BIOS", n.and_then(|n| n.vbios.clone())).mono().missing(nv_only),
                Row::new("Hardware ID", format!("{:04X}:{:04X}, subsystem {:08X}, revision {:02X}", a.vendor_id, a.device_id, a.subsystem_id, a.revision)).mono(),
                Row::new("Location", dev.and_then(|d| d.location.clone())),
            ],
        ),
        Section::new(
            t("Live readings"),
            vec![
                Row::new("Load", None::<String>).live(live("util")).missing(waiting),
                Row::new("Video memory in use", None::<String>).live(live("vram")).missing(waiting),
                Row::new("Temperature", None::<String>).live(live("temp")).missing(why(n.is_some() || perf.temperature_dc > 0)),
                Row::new("Graphics clock", None::<String>).live(live("clock")).missing(why(n.is_some())),
                Row::new("Memory clock", None::<String>).live(live("mem_clock")).missing(why(n.is_some() || perf.memory_hz > 0)),
                Row::new("Power draw", None::<String>).live(live("power")).missing(why(n.is_some())),
                Row::new("Fan", None::<String>).live(live("fan")).missing(why(n.is_some() || perf.fan_rpm > 0)),
                Row::new("Power limit", watts(f.power_limit_w)).missing(nv_only),
                Row::new("Power limit range", n.and_then(|n| Some(format!("{:.0} to {:.0} W", n.power_min_w?, n.power_max_w?)))).missing(nv_only),
                Row::new("Maximum operating temperature", f.temp_limit_c.map(|t| format!("{t} °C"))).missing(nv_only),
                Row::new("Slowdown temperature", n.and_then(|n| n.temp_slowdown).map(|t| format!("{t} °C"))).missing(nv_only),
                Row::new("Fans", n.and_then(|n| n.fans)).missing(nv_only),
            ],
        ),
        Section::new(
            t("Driver"),
            vec![
                Row::new("Driver version", &f.driver).mono(),
                Row::new("Windows driver version", &f.driver_full).mono(),
                Row::new("Release date", f.driver_date.as_deref().and_then(Date::parse).map(|d| d.with_age())),
                Row::new("Provider", dev.and_then(|d| d.driver_provider.clone())),
                Row::new("Driver model", kernel.and_then(|k| k.wddm())),
                match (f.hags_supported, f.hags_enabled) {
                    (Some(false), _) => Row::new("Hardware-accelerated GPU scheduling", "Not supported by this GPU").status(Status::Off),
                    (_, e) => Row::flag("Hardware-accelerated GPU scheduling", e, "On", "Off", true),
                },
            ],
        ),
    ];
    if f.link.is_some() {
        let now = Row::new("Running at", link_text(link.gen, link.width)).live(live("link"));
        let wired = link.wired_width.filter(|w| Some(*w) < link.max_width);
        out.push(Section::new(
            t("PCI Express"),
            vec![
                now.note("The generation drops at idle to save power and rises under load. The lane count should not change."),
                Row::new("Card supports", link_text(link.max_gen, link.max_width)).note(match wired {
                    Some(w) => format!("This model is built with {w} lanes, although it reports a x16 connector. Running at x{w} is full width for it."),
                    None => "The fastest link the card itself can use.".into(),
                }),
                Row::new("Slot supports", link_text(link.slot_gen, link.slot_width)),
                match (f.kind.as_str(), f.rebar) {
                    ("discrete", r) => Row::flag("Resizable BAR", r, "On", "Off", true)
                        .hint("Lets the CPU reach all video memory at once instead of through a 256 MB window. AMD calls it Smart Access Memory."),
                    _ => Row::new("Resizable BAR", "Not needed for integrated graphics").status(Status::Off),
                },
                Row::new("CPU-visible video memory", f.bar_bytes.map(bytes)),
            ],
        ));
    }
    out.push(Section::new(
        t("Graphics APIs"),
        vec![
            Row::new("DirectX", d3d.map(|d| format!("12 (feature level {})", d.feature_level.replace('_', ".")))).missing(&api_missing),
            Row::new("Shader model", d3d.and_then(|d| d.shader_model.clone())).missing(&api_missing),
            Row::new("Ray tracing", d3d.map(|d| d.raytracing.as_ref().map(|t| format!("DXR tier {t}")).unwrap_or("Not supported".into()))).missing(&api_missing),
            Row::new("Mesh shaders", d3d.map(|d| if d.mesh_shaders { "Supported" } else { "Not supported" })).missing(&api_missing),
            Row::new("Variable rate shading", d3d.map(|d| d.variable_rate_shading.as_ref().map(|t| format!("Tier {t}")).unwrap_or("Not supported".into()))).missing(&api_missing),
            Row::new("Vulkan", vk.map(|v| v.api.clone())).missing(&api_missing),
            Row::new("OpenGL", gl.map(|g| g.version.clone())).missing(&api_missing),
            match f.vendor.as_str() {
                "NVIDIA" => Row::new("CUDA", nvml::get().and_then(|n| n.cuda_version())).missing("The NVIDIA driver did not report its CUDA version."),
                _ => Row::new("CUDA", "Not supported").status(Status::Off).note("CUDA only exists on NVIDIA graphics cards."),
            },
        ],
    ));
    out.push(Section::new(
        t("Connected displays"),
        if f.displays.is_empty() {
            vec![Row::new("Displays", "None").note("No monitor is plugged into this GPU.")]
        } else {
            f.displays.iter().enumerate().map(|(i, d)| Row::new(format!("Display {}", i + 1), d)).collect()
        },
    ));
    out
}
