//! Active audio endpoints with the format Windows is mixing them at.
use crate::util::{u16_at, u32_at};
use serde::Serialize;
use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_DeviceInterface_FriendlyName, PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Endpoint {
    pub name: String,
    pub kind: String,
    pub adapter: Option<String>,
    pub output: bool,
    pub default: bool,
    pub default_communications: bool,
    pub channels: Option<u16>,
    pub sample_rate: Option<u32>,
    pub bits: Option<u16>,
    pub volume_pct: Option<u32>,
    pub muted: Option<bool>,
}

pub fn endpoints() -> Vec<Endpoint> {
    super::init_com();
    unsafe { read().unwrap_or_default() }
}

unsafe fn read() -> windows::core::Result<Vec<Endpoint>> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let id = |d: &IMMDevice| d.GetId().ok().map(|p| {
        let s = crate::util::from_wide_ptr(p.0);
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s
    });
    let mut out = vec![];
    for (flow, output) in [(eRender, true), (eCapture, false)] {
        let default = en.GetDefaultAudioEndpoint(flow, eConsole).ok().and_then(|d| id(&d));
        let comms = en.GetDefaultAudioEndpoint(flow, eCommunications).ok().and_then(|d| id(&d));
        let list = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            let d = list.Item(i)?;
            let me = id(&d);
            let p = d.OpenPropertyStore(STGM_READ)?;
            let mut e = Endpoint {
                name: text(&p, &PKEY_Device_FriendlyName).unwrap_or_else(|| "Unnamed audio device".into()),
                kind: text(&p, &PKEY_Device_DeviceDesc).unwrap_or_default(),
                adapter: text(&p, &PKEY_DeviceInterface_FriendlyName),
                output,
                default: me.is_some() && me == default,
                default_communications: me.is_some() && me == comms,
                ..Default::default()
            };
            if let Some(b) = blob(&p, &PKEY_AudioEngine_DeviceFormat) {
                e.channels = u16_at(&b, 2);
                e.sample_rate = u32_at(&b, 4);
                e.bits = u16_at(&b, 14);
                if u16_at(&b, 0) == Some(0xFFFE) {
                    e.bits = u16_at(&b, 18).filter(|&v| v > 0).or(e.bits); // valid bits inside the container
                }
            }
            if let Ok(v) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                e.volume_pct = v.GetMasterVolumeLevelScalar().ok().map(|v| (v * 100.0).round() as u32);
                e.muted = v.GetMute().ok().map(|m| m.as_bool());
            }
            out.push(e);
        }
    }
    out.sort_by_key(|e| (!e.output, !e.default));
    Ok(out)
}

unsafe fn text(p: &IPropertyStore, k: &PROPERTYKEY) -> Option<String> {
    let v = p.GetValue(k).ok()?;
    let s = v.to_string().trim().to_string();
    (!v.is_empty() && !s.is_empty()).then_some(s)
}

unsafe fn blob(p: &IPropertyStore, k: &PROPERTYKEY) -> Option<Vec<u8>> {
    let v: PROPVARIANT = p.GetValue(k).ok()?;
    let a = &v.Anonymous.Anonymous;
    if a.vt.0 != 65 {
        return None; // VT_BLOB
    }
    let b = &a.Anonymous.blob;
    (!b.pBlobData.is_null() && b.cbSize >= 16)
        .then(|| std::slice::from_raw_parts(b.pBlobData, b.cbSize as usize).to_vec())
}
