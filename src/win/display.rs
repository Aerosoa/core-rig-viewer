//! Active displays: signal, supported modes, HDR, scaling and EDID.
use super::gfx::luid_key;
use super::reg::{self, Root};
use crate::util::{u16_at, u32_at, utf16z, wide};
use serde::Serialize;
use windows::core::PCWSTR;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{LPARAM, LUID, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Monitor {
    pub name: Option<String>,
    pub gdi_name: String,
    pub device_path: String,
    pub adapter_luid: String,
    pub target_id: u32,
    pub connection: &'static str,
    pub internal: bool,
    pub width: u32,
    pub height: u32,
    pub signal_width: u32,
    pub signal_height: u32,
    pub hz: f64,
    pub pixel_clock_mhz: f64,
    pub interlaced: bool,
    pub rotation: u32,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
    pub color: Option<Color>,
    pub sdr_white_nits: Option<u32>,
    pub dpi: Option<u32>,
    pub modes: Vec<Mode>,
    pub edid: Option<Edid>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Color {
    pub hdr_supported: bool,
    pub hdr_on: bool,
    pub wide_supported: Option<bool>,
    pub wide_on: Option<bool>,
    pub encoding: &'static str,
    pub bits_per_channel: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

pub fn monitors() -> Vec<Monitor> {
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm).is_err() {
            return vec![];
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None).is_err() {
            return vec![];
        }
        let screens = screens();
        paths[..np as usize].iter().map(|p| one(p, &modes[..nm as usize], &screens)).collect()
    }
}

fn header<T>(kind: i32, luid: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(kind),
        size: std::mem::size_of::<T>() as u32,
        adapterId: luid,
        id,
    }
}

unsafe fn one(p: &DISPLAYCONFIG_PATH_INFO, modes: &[DISPLAYCONFIG_MODE_INFO], screens: &[Screen]) -> Monitor {
    let (src, tgt) = (&p.sourceInfo, &p.targetInfo);
    let mut m = Monitor {
        adapter_luid: luid_key(tgt.adapterId),
        target_id: tgt.id,
        connection: connection(tgt.outputTechnology.0),
        internal: matches!(tgt.outputTechnology.0 as u32, 0x8000_0000 | 6 | 11 | 13),
        rotation: match tgt.rotation {
            DISPLAYCONFIG_ROTATION_ROTATE90 => 90,
            DISPLAYCONFIG_ROTATION_ROTATE180 => 180,
            DISPLAYCONFIG_ROTATION_ROTATE270 => 270,
            _ => 0,
        },
        ..Default::default()
    };
    let ratio = |r: DISPLAYCONFIG_RATIONAL| if r.Denominator > 0 { r.Numerator as f64 / r.Denominator as f64 } else { 0.0 };
    m.hz = ratio(tgt.refreshRate);
    if let Some(s) = modes.get(src.Anonymous.modeInfoIdx as usize) {
        if s.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
            let s = s.Anonymous.sourceMode;
            (m.width, m.height, m.x, m.y) = (s.width, s.height, s.position.x, s.position.y);
        }
    }
    if let Some(t) = modes.get(tgt.Anonymous.modeInfoIdx as usize) {
        if t.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET {
            let v = t.Anonymous.targetMode.targetVideoSignalInfo;
            (m.signal_width, m.signal_height) = (v.activeSize.cx, v.activeSize.cy);
            m.pixel_clock_mhz = (v.pixelRate as f64 / 10_000.0).round() / 100.0;
            m.interlaced = v.scanLineOrdering.0 >= 2;
            if ratio(v.vSyncFreq) > 0.0 {
                m.hz = ratio(v.vSyncFreq);
            }
        }
    }
    m.primary = m.x == 0 && m.y == 0;

    let mut n = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>(1, src.adapterId, src.id),
        ..Default::default()
    };
    if DisplayConfigGetDeviceInfo(&mut n.header) == 0 {
        m.gdi_name = utf16z(&n.viewGdiDeviceName);
    }
    let mut t = DISPLAYCONFIG_TARGET_DEVICE_NAME {
        header: header::<DISPLAYCONFIG_TARGET_DEVICE_NAME>(2, tgt.adapterId, tgt.id),
        ..Default::default()
    };
    if DisplayConfigGetDeviceInfo(&mut t.header) == 0 {
        m.name = Some(utf16z(&t.monitorFriendlyDeviceName)).filter(|s| !s.trim().is_empty());
        m.device_path = utf16z(&t.monitorDevicePath);
    }
    m.color = color(tgt.adapterId, tgt.id);
    let mut w = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: header::<DISPLAYCONFIG_SDR_WHITE_LEVEL>(11, tgt.adapterId, tgt.id),
        ..Default::default()
    };
    if DisplayConfigGetDeviceInfo(&mut w.header) == 0 && w.SDRWhiteLevel > 0 {
        m.sdr_white_nits = Some(w.SDRWhiteLevel * 80 / 1000);
    }
    m.dpi = screens.iter().find(|s| s.gdi == m.gdi_name).and_then(|s| s.dpi);
    m.modes = supported_modes(&m.gdi_name);
    m.edid = edid_bytes(&m.device_path).and_then(|b| Edid::parse(&b));
    m
}

unsafe fn color(luid: LUID, id: u32) -> Option<Color> {
    #[repr(C)]
    #[derive(Default)]
    struct Info {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        flags: u32,
        encoding: u32,
        bits: u32,
        mode: u32,
    }
    let enc = |e: u32| match e {
        0 => "RGB",
        1 => "YCbCr 4:4:4",
        2 => "YCbCr 4:2:2",
        3 => "YCbCr 4:2:0",
        4 => "Intensity",
        _ => "Unknown",
    };
    // Newer query separates HDR from plain wide colour (Windows 11 24H2+).
    let mut i = Info { header: header::<Info>(15, luid, id), ..Default::default() };
    if DisplayConfigGetDeviceInfo(&mut i.header) == 0 {
        let b = |n: u32| i.flags >> n & 1 == 1;
        return Some(Color {
            hdr_supported: b(4),
            hdr_on: i.mode == 2,
            wide_supported: Some(b(6)),
            wide_on: Some(b(7)),
            encoding: enc(i.encoding),
            bits_per_channel: i.bits,
        });
    }
    let mut i = Info { header: header::<Info>(9, luid, id), ..Default::default() };
    i.header.size = 32;
    (DisplayConfigGetDeviceInfo(&mut i.header) == 0).then(|| Color {
        hdr_supported: i.flags & 1 != 0,
        hdr_on: i.flags & 2 != 0,
        wide_supported: None,
        wide_on: None,
        encoding: enc(i.encoding),
        bits_per_channel: i.bits,
    })
}

fn connection(t: i32) -> &'static str {
    match t as u32 {
        0 => "VGA",
        1 => "S-Video",
        2 => "Composite",
        3 => "Component",
        4 => "DVI",
        5 => "HDMI",
        6 => "Built-in (LVDS)",
        10 => "DisplayPort",
        11 => "Built-in (Embedded DisplayPort)",
        12 => "UDI",
        13 => "Built-in (UDI)",
        15 => "Miracast (wireless)",
        16 | 17 => "Virtual display",
        18 => "DisplayPort over USB4",
        0x8000_0000 => "Built-in",
        _ => "Other",
    }
}

struct Screen {
    gdi: String,
    dpi: Option<u32>,
}

unsafe fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> windows::core::BOOL {
        let out = &mut *(out.0 as *mut Vec<Screen>);
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut i.monitorInfo).as_bool() {
            let (mut x, mut y) = (0, 0);
            let dpi = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok().then_some(x);
            out.push(Screen { gdi: utf16z(&i.szDevice), dpi });
        }
        true.into()
    }
    let mut out: Vec<Screen> = vec![];
    let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut out as *mut _ as isize));
    out
}

unsafe fn supported_modes(gdi: &str) -> Vec<Mode> {
    let n = wide(gdi);
    let mut out = vec![];
    for i in 0.. {
        let mut d = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
        if !EnumDisplaySettingsExW(PCWSTR(n.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(i), &mut d, ENUM_DISPLAY_SETTINGS_FLAGS(0)).as_bool() {
            break;
        }
        if d.dmBitsPerPel >= 24 {
            out.push(Mode { width: d.dmPelsWidth, height: d.dmPelsHeight, hz: d.dmDisplayFrequency });
        }
    }
    out.sort();
    out.dedup();
    out
}

/// \\?\DISPLAY#GSM1234#5&abc&0&UID4353#{...} -> the EDID Windows cached for it.
pub fn edid_bytes(path: &str) -> Option<Vec<u8>> {
    let mut p = path.trim_start_matches(r"\\?\").split('#');
    let (bus, hw, inst) = (p.next()?, p.next()?, p.next()?);
    let key = format!(r"SYSTEM\CurrentControlSet\Enum\{bus}\{hw}\{inst}\Device Parameters");
    reg::get(Root::Machine, &key, "EDID")?.bin().map(<[u8]>::to_vec)
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct Edid {
    pub maker_id: String,
    pub product: String,
    pub serial_number: Option<u32>,
    pub serial_text: Option<String>,
    pub name: Option<String>,
    pub week: Option<u8>,
    pub year: Option<u32>,
    pub version: String,
    pub digital: bool,
    pub bit_depth: Option<u32>,
    pub width_cm: Option<u32>,
    pub height_cm: Option<u32>,
    pub gamma: Option<f64>,
    /// First detailed timing, which the standard defines as the panel's native mode.
    pub native: Option<Timing>,
    pub timings: Vec<Timing>,
    pub vertical_range_hz: Option<(u32, u32)>,
    pub max_pixel_clock_mhz: Option<u32>,
    pub hdr_pq: bool,
    pub hdr_hlg: bool,
    pub max_luminance_nits: Option<u32>,
    pub freesync_range_hz: Option<(u32, u32)>,
    pub hdmi_vrr_range_hz: Option<(u32, u32)>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq)]
pub struct Timing {
    pub width: u32,
    pub height: u32,
    pub hz: f64,
}

impl Edid {
    pub fn parse(d: &[u8]) -> Option<Edid> {
        if d.len() < 128 || d[..8] != [0, 255, 255, 255, 255, 255, 255, 0] {
            return None;
        }
        let id = u16::from_be_bytes([d[8], d[9]]);
        let letter = |s: u16| (b'@' + (id >> s & 31) as u8) as char;
        let mut e = Edid {
            maker_id: [letter(10), letter(5), letter(0)].iter().collect(),
            product: format!("{:04X}", u16_at(d, 10)?),
            serial_number: u32_at(d, 12).filter(|&v| v != 0 && v != 0x0101_0101),
            week: Some(d[16]).filter(|w| (1..=54).contains(w)),
            year: Some(1990 + d[17] as u32).filter(|&y| y > 1995),
            version: format!("{}.{}", d[18], d[19]),
            digital: d[20] & 0x80 != 0,
            width_cm: Some(d[21] as u32).filter(|&v| v > 0),
            height_cm: Some(d[22] as u32).filter(|&v| v > 0),
            gamma: Some(d[23]).filter(|&v| v != 255).map(|v| (v as f64 + 100.0) / 100.0),
            ..Default::default()
        };
        if e.digital && d[19] >= 4 {
            e.bit_depth = [None, Some(6), Some(8), Some(10), Some(12), Some(14), Some(16), None][(d[20] >> 4 & 7) as usize];
        }
        for o in [54, 72, 90, 108] {
            let b = &d[o..o + 18];
            if let Some(t) = timing(b) {
                e.native.get_or_insert(t);
                e.timings.push(t);
                continue;
            }
            let text = || {
                let s: String = b[5..18].iter().take_while(|&&c| c != 10 && c != 0).map(|&c| c as char).collect();
                Some(s.trim().to_string()).filter(|s| !s.is_empty())
            };
            match b[3] {
                0xFC => e.name = text(),
                0xFF => e.serial_text = text(),
                0xFD => {
                    let (lo, hi) = (if b[4] & 1 != 0 { 255 } else { 0 }, if b[4] & 2 != 0 { 255 } else { 0 });
                    e.vertical_range_hz = Some((b[5] as u32 + lo, b[6] as u32 + hi));
                    e.max_pixel_clock_mhz = Some(b[9] as u32 * 10).filter(|&v| v > 0);
                }
                _ => {}
            }
        }
        for ext in d[128..].chunks_exact(128) {
            if ext[0] == 2 {
                e.cta(ext);
            }
        }
        Some(e)
    }

    fn cta(&mut self, x: &[u8]) {
        let dtd = (x[2] as usize).clamp(4, 127);
        let mut i = 4;
        while i < dtd {
            let (tag, len) = (x[i] >> 5, (x[i] & 31) as usize);
            let Some(b) = x.get(i + 1..i + 1 + len) else { break };
            match (tag, b) {
                // HDR static metadata: supported curves, then peak luminance code
                (7, [6, eotf, rest @ ..]) => {
                    self.hdr_pq = eotf & 4 != 0;
                    self.hdr_hlg = eotf & 8 != 0;
                    self.max_luminance_nits =
                        rest.get(1).filter(|&&c| c > 0).map(|&c| (50.0 * 2f64.powf(c as f64 / 32.0)).round() as u32);
                }
                // AMD FreeSync vendor block
                (3, [0x1A, 0, 0, _, _, lo, hi, ..]) if lo < hi => self.freesync_range_hz = Some((*lo as u32, *hi as u32)),
                // HDMI Forum block carries the HDMI 2.1 VRR range
                (3, [0xD8, 0x5D, 0xC4, _, _, _, _, _, v, w, ..]) if v & 63 > 0 => {
                    let max = ((*v as u32 & 0xC0) << 2) | *w as u32;
                    self.hdmi_vrr_range_hz = Some((*v as u32 & 63, max)).filter(|r| r.1 > r.0);
                }
                _ => {}
            }
            i += 1 + len;
        }
        for b in x[dtd..127].chunks_exact(18) {
            match timing(b) {
                Some(t) => self.timings.push(t),
                None => break,
            }
        }
    }

    pub fn inches(&self) -> Option<f64> {
        let (w, h) = (self.width_cm? as f64, self.height_cm? as f64);
        Some(((w * w + h * h).sqrt() / 2.54 * 10.0).round() / 10.0)
    }
}

/// 18-byte detailed timing descriptor.
fn timing(b: &[u8]) -> Option<Timing> {
    let clock = u16_at(b, 0).filter(|&c| c > 0)? as f64 * 10_000.0;
    let at = |lo: usize, hi: usize, shift: u32| b[lo] as u32 | ((b[hi] as u32 >> shift & 15) << 8);
    let (ha, hb, va, vb) = (at(2, 4, 4), at(3, 4, 0), at(5, 7, 4), at(6, 7, 0));
    let total = (ha + hb) as f64 * (va + vb) as f64;
    (ha > 0 && va > 0).then(|| Timing { width: ha, height: va, hz: (clock / total * 100.0).round() / 100.0 })
}

/// Brand behind a three-letter EDID maker code.
pub fn maker(id: &str) -> Option<&'static str> {
    Some(match id {
        "AAC" | "ACR" => "Acer",
        "ACI" | "AUS" => "ASUS",
        "AOC" => "AOC",
        "APP" => "Apple",
        "AUO" => "AU Optronics",
        "BNQ" => "BenQ",
        "BOE" => "BOE",
        "CMN" | "CMO" => "Innolux",
        "CSO" => "CSOT",
        "DEL" => "Dell",
        "EIZ" | "ENC" => "EIZO",
        "FUS" => "Fujitsu",
        "GBT" => "Gigabyte",
        "GSM" => "LG",
        "HEC" | "HIS" => "Hisense",
        "HKC" => "HKC",
        "HPN" | "HWP" | "HPQ" => "HP",
        "HWV" | "HUW" => "Huawei",
        "IVM" => "iiyama",
        "KTC" => "KTC",
        "LEN" => "Lenovo",
        "LGD" => "LG Display",
        "MED" => "Medion",
        "MSI" => "MSI",
        "NEC" => "NEC",
        "PHL" => "Philips",
        "PAN" | "MEI" => "Panasonic",
        "RZR" => "Razer",
        "SAM" | "SEC" => "Samsung",
        "SDC" => "Samsung Display",
        "SHP" => "Sharp",
        "SNY" => "Sony",
        "TCL" => "TCL",
        "TSB" | "TOS" => "Toshiba",
        "VIZ" => "Vizio",
        "VSC" => "ViewSonic",
        "XMI" => "Xiaomi",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut d = vec![0u8; 256];
        d[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        d[8..10].copy_from_slice(&((7u16 << 10) | (19 << 5) | 13).to_be_bytes()); // GSM
        d[10] = 0x34;
        d[11] = 0x12;
        (d[16], d[17], d[18], d[19], d[20]) = (10, 33, 1, 4, 0xA5);
        (d[21], d[22], d[23]) = (60, 34, 120);
        // 2560x1440, blanking 160x81, clock 241.5 MHz -> 59.95 Hz
        d[54..66].copy_from_slice(&[0x56, 0x5E, 0x00, 0xA0, 0xA0, 0xA0, 0x29, 0x50, 0x30, 0x20, 0x35, 0x00]);
        d[72..90].copy_from_slice(b"\0\0\0\xFC\0LG ULTRA\n        ".get(..18).unwrap());
        d[126] = 1;
        d[128..136].copy_from_slice(&[2, 3, 11, 0, (7 << 5) | 6, 6, 5, 0]);
        d[136..139].copy_from_slice(&[96, 0, 0]);
        d
    }

    #[test]
    fn parses_edid() {
        let e = Edid::parse(&sample()).unwrap();
        assert_eq!((e.maker_id.as_str(), e.product.as_str(), e.year), ("GSM", "1234", Some(2023)));
        assert_eq!(e.name.as_deref(), Some("LG ULTRA"));
        assert_eq!(e.native, Some(Timing { width: 2560, height: 1440, hz: 59.95 }));
        assert_eq!(e.bit_depth, Some(8));
        assert!(e.hdr_pq && !e.hdr_hlg);
        assert_eq!(e.max_luminance_nits, Some(400));
        assert_eq!(e.inches(), Some(27.2));
        assert_eq!(maker(&e.maker_id), Some("LG"));
    }

    #[test]
    fn rejects_bad_edid() {
        assert!(Edid::parse(&[]).is_none());
        assert!(Edid::parse(&[1; 128]).is_none());
        let mut d = sample();
        d[130] = 255; // corrupt extension offset must not panic
        assert!(Edid::parse(&d).is_some());
    }
}
