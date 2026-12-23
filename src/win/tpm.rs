//! TPM facts from TPM Base Services. No elevation needed: only capabilities are read.
use serde::Serialize;
use std::ffi::c_void;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Tpm {
    /// None when the service itself could not be asked.
    pub present: Option<bool>,
    pub version: Option<String>,
    pub interface: Option<&'static str>,
    pub maker: Option<String>,
    pub firmware: Option<String>,
    /// "1.38"
    pub specification: Option<String>,
}

pub fn read() -> Tpm {
    type GetInfo = unsafe extern "system" fn(u32, *mut u32) -> u32;
    let Some(f) = (unsafe { super::dynamic::<GetInfo>("tbs.dll", "Tbsi_GetDeviceInfo") }) else { return Tpm::default() };
    let mut b = [0u32; 4]; // structVersion, tpmVersion, interfaceType, implRevision
    match unsafe { f(16, b.as_mut_ptr()) } {
        0 => {
            let t = Tpm {
                present: Some(true),
                version: match b[1] {
                    1 => Some("1.2".into()),
                    2 => Some("2.0".into()),
                    _ => None,
                },
                interface: match b[2] {
                    1 => Some("TIS"),
                    2 => Some("TrustZone"),
                    3 => Some("Hardware (CRB/TIS)"),
                    4 => Some("Emulated"),
                    5 => Some("SPB"),
                    _ => None,
                },
                ..Default::default()
            };
            if b[1] == 2 { with_properties(t, &properties().unwrap_or_default()) } else { t }
        }
        // TBS_E_TPM_NOT_FOUND
        0x8028400F => Tpm { present: Some(false), ..Default::default() },
        _ => Tpm::default(),
    }
}

/// TPM2_GetCapability for the fixed properties, starting at the family indicator.
const GET_CAPABILITY: [u8; 22] = [
    0x80, 0x01, // no sessions
    0, 0, 0, 22, // size
    0, 0, 0x01, 0x7A, // TPM2_CC_GetCapability
    0, 0, 0, 6, // TPM_CAP_TPM_PROPERTIES
    0, 0, 0x01, 0x00, // TPM_PT_FAMILY_INDICATOR
    0, 0, 0, 16, // how many
];

fn properties() -> Option<Vec<(u32, u32)>> {
    type Create = unsafe extern "system" fn(*const [u32; 2], *mut *mut c_void) -> u32;
    type Submit = unsafe extern "system" fn(*mut c_void, u32, u32, *const u8, u32, *mut u8, *mut u32) -> u32;
    type Close = unsafe extern "system" fn(*mut c_void) -> u32;
    unsafe {
        let lib = super::Lib::load("tbs.dll")?;
        let (create, submit, close): (Create, Submit, Close) = (lib.get("Tbsi_Context_Create")?, lib.get("Tbsip_Submit_Command")?, lib.get("Tbsip_Context_Close")?);
        let mut ctx = std::ptr::null_mut();
        // Version 2 parameters with the "include TPM 2.0" bit
        if create(&[2, 4], &mut ctx) != 0 {
            return None;
        }
        let (mut out, mut n) = ([0u8; 512], 512u32);
        let r = submit(ctx, 0, 200, GET_CAPABILITY.as_ptr(), 22, out.as_mut_ptr(), &mut n);
        close(ctx);
        (r == 0).then(|| parse(&out[..n as usize]))
    }
}

/// Tag, size, result code, "more data", capability, count, then (property, value) pairs, all big-endian.
fn parse(d: &[u8]) -> Vec<(u32, u32)> {
    let be = |o: usize| d.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    if be(6) != Some(0) || be(11) != Some(6) {
        return vec![];
    }
    (0..be(15).unwrap_or(0).min(64) as usize).map_while(|i| Some((be(19 + i * 8)?, be(23 + i * 8)?))).collect()
}

fn with_properties(mut t: Tpm, p: &[(u32, u32)]) -> Tpm {
    let get = |id: u32| p.iter().find(|x| x.0 == id).map(|x| x.1);
    let text = |v: u32| v.to_be_bytes().iter().filter(|b| b.is_ascii_graphic()).map(|&b| b as char).collect::<String>();
    t.maker = get(0x105).map(text).filter(|s| !s.is_empty()).map(|id| maker(&id));
    t.specification = get(0x102).filter(|&v| v > 0).map(|v| format!("{}.{:02}", v / 100, v % 100));
    t.firmware = get(0x10B).zip(get(0x10C)).map(|(a, b)| format!("{}.{}.{}.{}", a >> 16, a & 0xFFFF, b >> 16, b & 0xFFFF));
    t
}

fn maker(id: &str) -> String {
    match id {
        "INTC" => "Intel (built into the platform)",
        "AMD" => "AMD (built into the processor)",
        "IFX" => "Infineon",
        "STM" => "STMicroelectronics",
        "NTC" => "Nuvoton",
        "NTZ" => "Nationz",
        "QCOM" => "Qualcomm",
        "MSFT" => "Microsoft (virtual)",
        "VMW" => "VMware (virtual)",
        "IBM" => "IBM",
        other => other,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_capabilities() {
        let mut d = vec![0x80, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 6, 0, 0, 0, 4];
        for (k, v) in [(0x102u32, 138u32), (0x105, u32::from_be_bytes(*b"INTC")), (0x10B, 600 << 16 | 18), (0x10C, 30 << 16 | 2307)] {
            d.extend(k.to_be_bytes());
            d.extend(v.to_be_bytes());
        }
        let t = with_properties(Tpm::default(), &parse(&d));
        assert_eq!(t.maker.as_deref(), Some("Intel (built into the platform)"));
        assert_eq!((t.specification.as_deref(), t.firmware.as_deref()), (Some("1.38"), Some("600.18.30.2307")));
        // A refused command and a cut-off reply give nothing instead of garbage
        d[9] = 1;
        assert!(parse(&d).is_empty() && parse(&[0; 12]).is_empty());
    }
}
