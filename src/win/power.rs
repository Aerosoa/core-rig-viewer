//! Active power plan and its settings.
use crate::util::utf16z;
use serde::Serialize;
use windows::core::GUID;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::System::Power::*;

const PROCESSOR: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
const DISPLAY: GUID = GUID::from_u128(0x7516b95f_f776_4464_8c53_06167f40cc99);
const SLEEP: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
const PCIE: GUID = GUID::from_u128(0x501a4d13_42af_4429_9fd1_a8218c268e20);
const USB: GUID = GUID::from_u128(0x2a737441_1930_4402_8d77_b2bebba308a3);

#[derive(Clone, Debug, Default, Serialize)]
pub struct Plan {
    pub guid: String,
    pub name: Option<String>,
    pub cpu_min_pct: Option<u32>,
    pub cpu_max_pct: Option<u32>,
    pub cooling_active: Option<bool>,
    pub display_off_s: Option<u32>,
    pub sleep_after_s: Option<u32>,
    pub hibernate_after_s: Option<u32>,
    pub pcie_aspm: Option<u32>,
    pub usb_selective_suspend: Option<bool>,
}

/// `ac` picks the plugged-in values, otherwise the on-battery ones.
pub fn plan(ac: bool) -> Option<Plan> {
    unsafe {
        let mut p = std::ptr::null_mut();
        PowerGetActiveScheme(None, &mut p).ok().ok()?;
        let g = *p;
        LocalFree(Some(HLOCAL(p as _)));
        let get = |sub: &GUID, id: u128| {
            let (s, mut v) = (GUID::from_u128(id), 0u32);
            let ok = if ac {
                PowerReadACValueIndex(None, Some(&g), Some(sub), Some(&s), &mut v).0 == 0
            } else {
                PowerReadDCValueIndex(None, Some(&g), Some(sub), Some(&s), &mut v) == 0
            };
            ok.then_some(v)
        };
        let mut n = 0u32;
        let _ = PowerReadFriendlyName(None, Some(&g), None, None, None, &mut n);
        let mut b = vec![0u16; (n as usize / 2).max(1)];
        let named = PowerReadFriendlyName(None, Some(&g), None, None, Some(b.as_mut_ptr() as _), &mut n).0 == 0;
        Some(Plan {
            guid: format!("{g:?}").to_ascii_lowercase(),
            name: named.then(|| utf16z(&b)).filter(|s| !s.is_empty()),
            cpu_min_pct: get(&PROCESSOR, 0x893dee8e_2bef_41e0_89c6_b55d0929964c),
            cpu_max_pct: get(&PROCESSOR, 0xbc5038f7_23e0_4960_96da_33abaf5935ec),
            cooling_active: get(&PROCESSOR, 0x94d3a615_a899_4ac5_ae2b_e4d8f634367f).map(|v| v == 1),
            display_off_s: get(&DISPLAY, 0x3c0bc021_c8a8_4e07_a973_6b14cbcb2b7e),
            sleep_after_s: get(&SLEEP, 0x29f6c1db_86da_48c5_9fdb_f2b67b1f44da),
            hibernate_after_s: get(&SLEEP, 0x9d7815a6_7ee4_497e_8888_515a05f02364),
            pcie_aspm: get(&PCIE, 0xee12f906_d277_404b_b6da_e5fa1a576df5),
            usb_selective_suspend: get(&USB, 0x48e6b7a6_50f5_4782_a5d4_53bb8f07e226).map(|v| v == 1),
        })
    }
}

/// "saver", "balanced", "high", "ultimate" or "custom", from the well-known plan ids.
pub fn kind(guid: &str) -> &'static str {
    match guid {
        "a1841308-3541-4fab-bc81-f71556f20b4a" => "saver",
        "381b4222-f694-41f0-9685-ff5bb260df2e" => "balanced",
        "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c" => "high",
        "e9a42b02-d5df-448d-aa00-03f14749eb61" => "ultimate",
        _ => "custom",
    }
}

/// The Settings "Power mode" slider, which only applies on top of Balanced.
pub fn mode() -> Option<String> {
    type F = unsafe extern "system" fn(*mut GUID) -> u32;
    let f = unsafe { super::dynamic::<F>("powrprof.dll", "PowerGetEffectiveOverlayScheme") }?;
    let mut g = GUID::zeroed();
    if unsafe { f(&mut g) } != 0 {
        return None;
    }
    Some(match format!("{g:?}").to_ascii_lowercase().as_str() {
        "961cc777-2547-4f9d-8174-7d86181b8a7a" => "Best power efficiency".into(),
        "00000000-0000-0000-0000-000000000000" => "Balanced".into(),
        "3af9b8d9-7c97-431d-ad78-34a8bfea439f" => "Better performance".into(),
        "ded574b5-45a0-4f42-8737-46345c09c238" => "Best performance".into(),
        other => format!("Custom ({other})"),
    })
}

pub fn on_ac() -> Option<bool> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    match s.ACLineStatus {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}
