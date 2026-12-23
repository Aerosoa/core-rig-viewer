//! One module per category. Each returns sections, typed facts and raw data, and
//! runs on its own thread. A failure in one never affects the others.
pub mod board;
pub mod cpu;
pub mod displays;
pub mod gpu;
pub mod memory;
pub mod network;
pub mod overview;
pub mod peripherals;
pub mod power;
pub mod storage;
pub mod system;

use crate::win::{gfx, pnp};
use std::sync::OnceLock;

/// Category ids and titles in sidebar order.
pub const CATEGORIES: [(&str, &str); 11] = [
    ("overview", "Overview"),
    ("cpu", "Processor"),
    ("gpu", "Graphics"),
    ("memory", "Memory"),
    ("board", "Motherboard & BIOS"),
    ("storage", "Storage"),
    ("displays", "Displays"),
    ("network", "Network"),
    ("power", "Power & Thermals"),
    ("peripherals", "Audio & Peripherals"),
    ("system", "Drivers & System"),
];

/// Expensive reads several collectors need. Whoever asks first does the work,
/// the others wait for it.
#[derive(Default)]
pub struct Shared {
    devices: OnceLock<Vec<pnp::Device>>,
    adapters: OnceLock<Vec<gfx::Adapter>>,
}

impl Shared {
    pub fn devices(&self) -> &[pnp::Device] {
        self.devices.get_or_init(pnp::devices)
    }
    pub fn adapters(&self) -> &[gfx::Adapter] {
        self.adapters.get_or_init(gfx::adapters)
    }
}
