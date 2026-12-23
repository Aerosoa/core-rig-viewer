//! Keyboards, mice and game controllers.
use crate::util::utf16z;
use serde::Serialize;
use windows::Win32::UI::Input::*;

#[derive(Clone, Debug, Serialize)]
pub struct RawDevice {
    /// Plug and Play instance id.
    pub id: String,
    /// "mouse", "keyboard" or "controller"
    pub kind: &'static str,
    pub buttons: Option<u32>,
    pub keys: Option<u32>,
}

pub fn devices() -> Vec<RawDevice> {
    unsafe {
        let size = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0u32;
        GetRawInputDeviceList(None, &mut n, size);
        let mut l = vec![RAWINPUTDEVICELIST::default(); n as usize + 8];
        n = l.len() as u32;
        let got = GetRawInputDeviceList(Some(l.as_mut_ptr()), &mut n, size);
        if got == u32::MAX {
            return vec![];
        }
        l[..got as usize].iter().filter_map(|d| one(d)).collect()
    }
}

unsafe fn one(d: &RAWINPUTDEVICELIST) -> Option<RawDevice> {
    let mut name = [0u16; 512];
    let mut n = 512u32;
    if GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICENAME, Some(name.as_mut_ptr() as _), &mut n) as i32 <= 0 {
        return None;
    }
    let path = utf16z(&name);
    // \\?\HID#VID_046D&PID_C08B#7&abc&0&0000#{class guid}
    let mut p = path.trim_start_matches(r"\\?\").split('#');
    let id = format!(r"{}\{}\{}", p.next()?, p.next()?, p.next()?);
    let mut i = RID_DEVICE_INFO { cbSize: std::mem::size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
    let mut n = i.cbSize;
    if GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICEINFO, Some(&mut i as *mut _ as _), &mut n) as i32 <= 0 {
        return None;
    }
    let some = |v: u32| Some(v).filter(|&v| v > 0);
    match i.dwType {
        RIM_TYPEMOUSE => Some(RawDevice { id, kind: "mouse", buttons: some(i.Anonymous.mouse.dwNumberOfButtons), keys: None }),
        RIM_TYPEKEYBOARD => {
            Some(RawDevice { id, kind: "keyboard", buttons: None, keys: some(i.Anonymous.keyboard.dwNumberOfKeysTotal) })
        }
        // Generic desktop page: joystick (4) and gamepad (5)
        _ if i.Anonymous.hid.usUsagePage == 1 && matches!(i.Anonymous.hid.usUsage, 4 | 5) => {
            Some(RawDevice { id, kind: "controller", buttons: None, keys: None })
        }
        _ => None,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct XPad {
    pub slot: u32,
    pub kind: &'static str,
    pub wireless: bool,
    pub battery: Option<&'static str>,
}

/// Controllers that speak XInput (Xbox and compatible pads).
pub fn xinput() -> Vec<XPad> {
    let Some(lib) = super::Lib::load("xinput1_4.dll") else { return vec![] };
    type State = unsafe extern "system" fn(u32, *mut u8) -> u32;
    type Caps = unsafe extern "system" fn(u32, u32, *mut u8) -> u32;
    type Batt = unsafe extern "system" fn(u32, u8, *mut u8) -> u32;
    unsafe {
        let (Some(state), Some(caps), Some(batt)) = (
            lib.get::<State>("XInputGetState"),
            lib.get::<Caps>("XInputGetCapabilities"),
            lib.get::<Batt>("XInputGetBatteryInformation"),
        ) else {
            return vec![];
        };
        (0..4)
            .filter_map(|slot| {
                let mut s = [0u32; 8];
                if state(slot, s.as_mut_ptr() as _) != 0 {
                    return None;
                }
                let mut c = [0u32; 8];
                let ok = caps(slot, 0, c.as_mut_ptr() as _) == 0;
                let c = std::slice::from_raw_parts(c.as_ptr() as *const u8, 32);
                let mut b = [0u8; 4];
                let bok = batt(slot, 0, b.as_mut_ptr()) == 0;
                Some(XPad {
                    slot: slot + 1,
                    kind: match c[1] {
                        1 => "Gamepad",
                        2 => "Wheel",
                        3 => "Arcade stick",
                        4 => "Flight stick",
                        6 | 7 | 11 => "Guitar",
                        8 => "Drum kit",
                        _ => "Controller",
                    },
                    wireless: ok && c[2] & 2 != 0,
                    battery: (bok && matches!(b[0], 2 | 3)).then(|| ["Empty", "Low", "Medium", "Full"][(b[1] & 3) as usize]),
                })
            })
            .collect()
    }
}
