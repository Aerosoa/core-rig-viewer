//! Live readings. One sampler, polled about once a second while the window is visible.
use crate::collectors::memory;
use crate::facts::Process;
use crate::util::{bytes, commas, duration, ghz};
use crate::win::gfx::{self, Kernel};
use crate::win::nvml::{self, LiveGpu};
use crate::win::pdh::Pdh;
use crate::win::proc::{self, Proc};
use crate::win::{cpu, disk, net};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

const FREQ: &str = r"\Processor Information(_Total)\Actual Frequency";
const LIMIT: &str = r"\Processor Information(_Total)\% Performance Limit";
const ENERGY: &str = r"\Energy Meter(*)\Power";
const ENGINES: &str = r"\GPU Engine(*)\Utilization Percentage";
const VRAM: &str = r"\GPU Adapter Memory(*)\Dedicated Usage";

#[derive(Clone, Debug, Default, Serialize)]
pub struct Live {
    /// Ready-to-show text by the `live` key of a row.
    pub rows: BTreeMap<String, String>,
    pub cpu: f64,
    pub threads: Vec<f64>,
    pub cpu_mhz: Option<u32>,
    pub cpu_w: Option<f64>,
    pub mem_percent: u32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub gpus: Vec<Gpu>,
    pub nets: Vec<Net>,
    pub drives: Vec<Temp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processes: Option<Vec<Process>>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Gpu {
    pub luid: String,
    pub util: Option<f64>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub temp: Option<f64>,
    pub power: Option<f64>,
    pub clock: Option<u32>,
    pub fan: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Net {
    pub index: u32,
    pub rx_bps: f64,
    pub tx_bps: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Temp {
    pub index: u32,
    pub celsius: i64,
}

pub struct Sampler {
    pdh: Pdh,
    /// Only built when a graphics card has no NVML, because it covers every process.
    gpu_pdh: Option<Pdh>,
    cards: Vec<(gfx::Adapter, Option<usize>)>,
    times: Vec<(u64, u64, u64)>,
    nets: Vec<net::IfStat>,
    procs: HashMap<u32, Proc>,
    at: Instant,
    procs_at: Instant,
    drives: Vec<Temp>,
    tick: u32,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    pub fn new() -> Sampler {
        let st = nvml::get().map(|n| n.statics()).unwrap_or_default();
        let cards: Vec<_> = gfx::adapters()
            .into_iter()
            .filter(|a| !a.software)
            .map(|a| {
                let i = crate::collectors::gpu::nvml_for(&a, &st).map(|s| s.index);
                (a, i)
            })
            .collect();
        Sampler {
            pdh: Pdh::new(&[FREQ, LIMIT, ENERGY]),
            gpu_pdh: cards.iter().any(|c| c.1.is_none()).then(|| Pdh::new(&[ENGINES, VRAM])),
            cards,
            times: cpu::times(),
            nets: net::table(),
            procs: proc::list(),
            at: Instant::now(),
            procs_at: Instant::now(),
            drives: vec![],
            tick: 0,
        }
    }

    /// Everything that changed since the previous call.
    pub fn sample(&mut self) -> Live {
        let mut o = Live::default();
        let secs = self.at.elapsed().as_secs_f64().max(0.05);
        self.at = Instant::now();
        let mut put = |k: &str, v: String| {
            o.rows.insert(k.to_string(), v);
        };

        // Processor
        let now = cpu::times();
        o.threads = cpu::load(&self.times, &now);
        self.times = now;
        o.cpu = if o.threads.is_empty() { 0.0 } else { (o.threads.iter().sum::<f64>() / o.threads.len() as f64 * 10.0).round() / 10.0 };
        self.pdh.collect();
        o.cpu_mhz = self.pdh.get(FREQ).map(|v| v.round() as u32).filter(|&v| v > 100);
        // The meter reports milliwatts for the whole processor package
        let mw: f64 = self.pdh.all(ENERGY).iter().filter(|(n, _)| n.to_ascii_lowercase().ends_with("_pkg")).map(|p| p.1).sum();
        o.cpu_w = Some((mw / 100.0).round() / 10.0).filter(|&w| w > 0.0 && w < 2000.0);
        if let Some(m) = o.cpu_mhz {
            put("cpu_mhz", ghz(m));
        }
        if let Some(w) = o.cpu_w {
            put("cpu_w", format!("{w:.1} W"));
        }
        if let Some(l) = self.pdh.get(LIMIT) {
            put("cpu_limit", if l >= 99.5 { "None (100%)".into() } else { format!("Limited to {l:.0}%") });
        }
        put("uptime", duration(unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000));

        // Memory
        let m = memory::status();
        o.mem_percent = m.dwMemoryLoad;
        o.mem_total = m.ullTotalPhys;
        o.mem_used = m.ullTotalPhys - m.ullAvailPhys;
        put("mem_used", format!("{} ({}%)", bytes(o.mem_used), m.dwMemoryLoad));
        put("mem_avail", bytes(m.ullAvailPhys));
        put("mem_commit", format!("{} of {}", bytes(m.ullTotalPageFile - m.ullAvailPageFile), bytes(m.ullTotalPageFile)));

        // Graphics
        let nv = nvml::get().map(|n| n.live()).unwrap_or_default();
        let (engines, vram) = match &self.gpu_pdh {
            Some(p) => {
                p.collect();
                (p.all(ENGINES), p.all(VRAM))
            }
            None => (vec![], vec![]),
        };
        let mut limits: Vec<&str> = vec![];
        for (a, idx) in &self.cards {
            let n = idx.and_then(|i| nv.get(i));
            let g = match n {
                Some(n) => from_nvml(a, n),
                None => from_kernel(a, &engines, &vram),
            };
            if let Some(n) = n {
                limits.extend(n.limits.iter().filter(|l| **l != "Power limit"));
            }
            let mut put = |k: &str, v: Option<String>| {
                if let Some(v) = v {
                    o.rows.insert(format!("gpu:{}:{k}", a.luid), v);
                }
            };
            put("util", g.util.map(|v| format!("{v:.0}%")));
            put("vram", g.vram_used.map(|u| match g.vram_total {
                Some(t) => format!("{} of {} ({:.0}%)", bytes(u), bytes(t), u as f64 / t.max(1) as f64 * 100.0),
                None => bytes(u),
            }));
            put("temp", g.temp.map(|t| format!("{t:.0} °C")));
            put("clock", g.clock.map(|c| format!("{c} MHz")));
            put("power", g.power.map(|p| format!("{p:.1} W")));
            put("mem_clock", n.and_then(|n| n.mem_clock).map(|c| format!("{c} MHz")));
            put("link", n.and_then(|n| crate::collectors::gpu::link_text(n.gen, n.width)));
            let rpm = n.and_then(|n| n.fan_rpm);
            let fan = match (g.fan, rpm) {
                (Some(0), _) | (None, Some(0)) => Some("Stopped (cool enough)".to_string()),
                (Some(p), Some(r)) => Some(format!("{p}% ({} RPM)", commas(r as u64))),
                (Some(p), None) => Some(format!("{p}%")),
                (None, Some(r)) => Some(format!("{} RPM", commas(r as u64))),
                _ => None,
            };
            put("fan", fan.clone());
            if let Some(f) = fan {
                o.rows.insert(format!("fan:{} fan", a.name), f);
            }
            o.gpus.push(g);
        }
        if !nv.is_empty() {
            limits.dedup();
            o.rows.insert("gpu_limits".into(), if limits.is_empty() { "None".into() } else { limits.join(", ") });
        }

        // Network rates from the interface counters
        let now = net::table();
        for n in &now {
            let Some(b) = self.nets.iter().find(|b| b.index == n.index) else { continue };
            let (rx, tx) = (n.received.saturating_sub(b.received) as f64 / secs, n.sent.saturating_sub(b.sent) as f64 / secs);
            o.rows.insert(format!("net:{}:rx", n.index), format!("{} · {}/s", bytes(n.received), bytes(rx as u64)));
            o.rows.insert(format!("net:{}:tx", n.index), format!("{} · {}/s", bytes(n.sent), bytes(tx as u64)));
            if n.media_connected && n.hardware {
                o.nets.push(Net { index: n.index, rx_bps: rx * 8.0, tx_bps: tx * 8.0 });
            }
        }
        self.nets = now;

        // Drives warm up slowly and each read wakes the controller, so look every ten seconds
        if self.tick % 10 == 0 {
            self.drives = (0..16)
                .filter_map(|i| Some(Temp { index: i, celsius: disk::nvme_health(i).map(|h| h.temperature_c).or_else(|| disk::temperature(i))? }))
                .collect();
        }
        for d in &self.drives {
            o.rows.insert(format!("drive:{}:temp", d.index), format!("{} °C", d.celsius));
        }
        o.drives = self.drives.clone();

        if self.tick % 3 == 2 {
            let now = proc::list();
            let span = (self.procs_at.elapsed().as_nanos() / 100) as u64;
            o.processes = Some(proc::top(proc::groups(&self.procs, &now, span, o.threads.len() as u32), 8));
            self.procs = now;
            self.procs_at = Instant::now();
        }
        self.tick = self.tick.wrapping_add(1);
        o
    }
}

fn from_nvml(a: &gfx::Adapter, n: &LiveGpu) -> Gpu {
    Gpu {
        luid: a.luid.clone(),
        util: n.util.map(|u| u as f64),
        vram_used: n.vram_used,
        vram_total: n.vram_total,
        temp: n.temp.map(|t| t as f64),
        power: n.power,
        clock: n.clock,
        fan: n.fan,
    }
}

/// AMD, Intel and older cards: the same counters Task Manager reads.
fn from_kernel(a: &gfx::Adapter, engines: &[(String, f64)], vram: &[(String, f64)]) -> Gpu {
    // Instances look like "pid_4_luid_0x00000000_0x0000C4EA_phys_0_eng_3_engtype_3D"
    let mine = |n: &str| {
        let n = n.to_ascii_lowercase();
        n.split_once("luid_").is_some_and(|(_, r)| r.replace("0x", "").starts_with(&a.luid))
    };
    let mut by_type: HashMap<String, f64> = HashMap::new();
    for (n, v) in engines.iter().filter(|(n, _)| mine(n)) {
        let k = n.split("_phys_").nth(1).unwrap_or("").to_string();
        *by_type.entry(k).or_default() += v;
    }
    let perf = Kernel::open(a.raw_luid).and_then(|k| k.perf()).unwrap_or_default();
    Gpu {
        luid: a.luid.clone(),
        util: by_type.values().copied().reduce(f64::max).map(|v| v.min(100.0)),
        vram_used: vram.iter().find(|(n, _)| mine(n)).map(|v| v.1 as u64),
        vram_total: Some(a.dedicated_video_memory).filter(|&v| v > 0),
        temp: (perf.temperature_dc > 0).then_some(perf.temperature_dc as f64 / 10.0),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_this_pc() {
        let mut s = Sampler::new();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let l = s.sample();
        assert!(l.cpu >= 0.0 && l.cpu <= 100.0 && !l.threads.is_empty());
        assert!(l.mem_used > 0 && l.mem_used <= l.mem_total);
        assert!(l.rows.contains_key("mem_used") && l.rows.contains_key("uptime"));
    }

    #[test]
    fn matches_counter_instances_to_cards() {
        let a = gfx::Adapter {
            name: "x".into(),
            luid: "00000000_0000c4ea".into(),
            vendor_id: 0,
            device_id: 0,
            subsystem_id: 0,
            revision: 0,
            dedicated_video_memory: 100,
            dedicated_system_memory: 0,
            shared_system_memory: 0,
            software: false,
            raw_luid: Default::default(),
        };
        let e = [
            ("pid_4_luid_0x00000000_0x0000C4EA_phys_0_eng_0_engtype_3D".to_string(), 30.0),
            ("pid_9_luid_0x00000000_0x0000C4EA_phys_0_eng_0_engtype_3D".to_string(), 25.0),
            ("pid_9_luid_0x00000000_0x0000C4EA_phys_0_eng_1_engtype_Copy".to_string(), 5.0),
            ("pid_9_luid_0x00000000_0x0000FFFF_phys_0_eng_0_engtype_3D".to_string(), 90.0),
        ];
        let v = [("luid_0x00000000_0x0000C4EA_phys_0".to_string(), 40.0)];
        let g = from_kernel(&a, &e, &v);
        assert_eq!((g.util, g.vram_used), (Some(55.0), Some(40)));
    }
}
