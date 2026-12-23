//! WMI/CIM over native COM, so no PowerShell process is ever started.
use crate::util::Date;
use serde_json::{json, Map, Value};
use windows::core::{Interface, BSTR};
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::*;
use windows::Win32::System::Wmi::*;

#[derive(Clone, Debug)]
pub struct Obj(pub Map<String, Value>);

impl Obj {
    pub fn s(&self, k: &str) -> Option<String> {
        match self.0.get(k)? {
            Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        }
    }
    pub fn u(&self, k: &str) -> Option<u64> {
        let v = self.0.get(k)?;
        v.as_u64().or_else(|| v.as_str()?.parse().ok())
    }
    pub fn b(&self, k: &str) -> Option<bool> {
        self.0.get(k)?.as_bool()
    }
    pub fn date(&self, k: &str) -> Option<Date> {
        Date::parse(self.0.get(k)?.as_str()?)
    }
    /// Array of numbers (WMI flattens single values too).
    pub fn nums(&self, k: &str) -> Vec<u64> {
        match self.0.get(k) {
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_u64).collect(),
            Some(v) => v.as_u64().into_iter().collect(),
            None => vec![],
        }
    }
    pub fn strs(&self, k: &str) -> Vec<String> {
        match self.0.get(k) {
            Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            Some(Value::String(s)) => vec![s.clone()],
            _ => vec![],
        }
    }
}

impl serde::Serialize for Obj {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(s)
    }
}

#[derive(Clone, Debug)]
pub enum WmiError {
    Denied,
    Other(String),
}

impl WmiError {
    pub fn json(&self) -> Value {
        match self {
            WmiError::Denied => json!({ "unavailable": "Access denied. Needs administrator rights." }),
            WmiError::Other(s) => json!({ "unavailable": s }),
        }
    }
}

impl From<windows::core::Error> for WmiError {
    fn from(e: windows::core::Error) -> Self {
        match e.code().0 as u32 {
            // WBEM_E_ACCESS_DENIED, E_ACCESSDENIED, "access to a CIM resource was not available"
            0x80041003 | 0x80070005 => WmiError::Denied,
            c => WmiError::Other(match c {
                0x80041010 => "This Windows version does not have this class.".into(),
                0x8004100C => "Not supported by this hardware or driver.".into(),
                0x8004100E => "This Windows version does not have this namespace.".into(),
                _ => format!("{} (0x{c:08X})", e.message().trim()),
            }),
        }
    }
}

pub struct Wmi(IWbemServices);

impl Wmi {
    pub fn open(namespace: &str) -> Result<Wmi, WmiError> {
        super::init_com();
        unsafe {
            let loc: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let e = BSTR::new();
            let svc = loc.ConnectServer(&BSTR::from(namespace), &e, &e, &e, 0, &e, None)?;
            CoSetProxyBlanket(
                &svc,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            Ok(Wmi(svc))
        }
    }

    pub fn query(&self, wql: &str) -> Result<Vec<Obj>, WmiError> {
        let mut out = vec![];
        unsafe {
            let en = self.0.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(wql),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )?;
            loop {
                let (mut row, mut n) = ([None], 0u32);
                // 20 s per object is a guard against a hung provider, not a normal wait.
                let hr = en.Next(20_000, &mut row, &mut n);
                if let (1.., Some(o)) = (n, row[0].take()) {
                    out.push(Obj(object(&o)?));
                    continue;
                }
                hr.ok()?;
                if hr.0 == WBEM_S_TIMEDOUT.0 {
                    return Err(WmiError::Other("The Windows provider did not answer in time.".into()));
                }
                return Ok(out);
            }
        }
    }
}

/// Queries one class and records the answer (or why there is none) in `raw`.
pub fn fetch(raw: &mut crate::model::Raw, ns: &str, wql: &str) -> Result<Vec<Obj>, WmiError> {
    let r = Wmi::open(ns).and_then(|w| w.query(wql));
    let class = wql.split_whitespace().skip_while(|w| !w.eq_ignore_ascii_case("from")).nth(1).unwrap_or(wql);
    let key = format!("WMI {ns} : {class}");
    match &r {
        Ok(v) => raw.put(key, v),
        Err(e) => raw.put(key, e.json()),
    }
    r
}

unsafe fn object(o: &IWbemClassObject) -> Result<Map<String, Value>, WmiError> {
    let mut m = Map::new();
    o.BeginEnumeration(WBEM_FLAG_NONSYSTEM_ONLY.0)?;
    loop {
        let (mut name, mut v, mut ty, mut flavor) = (BSTR::new(), VARIANT::default(), 0i32, 0i32);
        o.Next(0, &mut name, &mut v, &mut ty, &mut flavor)?;
        if name.is_empty() {
            break; // WBEM_S_NO_MORE_DATA is a success code
        }
        m.insert(name.to_string(), value(&v, ty & 0xFFF));
    }
    let _ = o.EndEnumeration();
    Ok(m)
}

const CIM_SINT64: i32 = 20;
const CIM_UINT64: i32 = 21;
const CIM_UINT32: i32 = 19;
const CIM_DATETIME: i32 = 101;

fn text(s: String, cim: i32) -> Value {
    match cim {
        CIM_UINT64 => s.parse::<u64>().map(Value::from).unwrap_or(Value::String(s)),
        CIM_SINT64 => s.parse::<i64>().map(Value::from).unwrap_or(Value::String(s)),
        CIM_DATETIME => Value::String(cim_date(&s)),
        _ => Value::String(s),
    }
}

/// "20240524030000.000000+180" -> "2024-05-24T03:00:00+180"; intervals pass through.
fn cim_date(s: &str) -> String {
    if s.len() >= 25 && s[..14].bytes().all(|b| b.is_ascii_digit()) && !s.contains(':') {
        format!("{}-{}-{}T{}:{}:{}{}", &s[..4], &s[4..6], &s[6..8], &s[8..10], &s[10..12], &s[12..14], &s[21..])
    } else {
        s.to_string()
    }
}

fn int(v: i64, cim: i32) -> Value {
    if cim == CIM_UINT32 { json!(v as u32) } else { json!(v) }
}

unsafe fn value(v: &VARIANT, cim: i32) -> Value {
    let a = &v.Anonymous.Anonymous;
    let (vt, u) = (a.vt.0, &a.Anonymous);
    if vt & VT_ARRAY.0 != 0 {
        return array(u.parray, vt & 0xFFF, cim);
    }
    match a.vt {
        VT_BSTR => text(u.bstrVal.to_string(), cim),
        VT_BOOL => json!(u.boolVal.as_bool()),
        VT_I4 | VT_INT => int(u.lVal as i64, cim),
        VT_UI4 | VT_UINT => json!(u.ulVal),
        VT_I2 => json!(u.iVal),
        VT_UI2 => json!(u.uiVal),
        VT_I1 => json!(u.cVal),
        VT_UI1 => json!(u.bVal),
        VT_I8 => json!(u.llVal),
        VT_UI8 => json!(u.ullVal),
        VT_R4 => json!(u.fltVal),
        VT_R8 => json!(u.dblVal),
        VT_UNKNOWN => u
            .punkVal
            .as_ref()
            .and_then(|p| p.cast::<IWbemClassObject>().ok())
            .and_then(|o| object(&o).ok())
            .map(Value::Object)
            .unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

unsafe fn array(p: *mut SAFEARRAY, vt: u16, cim: i32) -> Value {
    if p.is_null() {
        return Value::Null;
    }
    let (Ok(lo), Ok(hi)) = (SafeArrayGetLBound(p, 1), SafeArrayGetUBound(p, 1)) else { return Value::Null };
    let mut out = vec![];
    for i in lo..=hi {
        let mut slot = 0u64; // large enough for every element type below
        if SafeArrayGetElement(p, &i, &mut slot as *mut u64 as _).is_err() {
            break;
        }
        let b = slot.to_le_bytes();
        out.push(match VARENUM(vt) {
            VT_BSTR => text(BSTR::from_raw(slot as *const u16).to_string(), cim),
            VT_BOOL => json!(slot as u16 != 0),
            VT_I4 | VT_INT => int(i32::from_le_bytes(b[..4].try_into().unwrap()) as i64, cim),
            VT_UI4 | VT_UINT => json!(slot as u32),
            VT_I2 => json!(slot as u16 as i16),
            VT_UI2 => json!(slot as u16),
            VT_UI1 | VT_I1 => json!(slot as u8),
            VT_R4 => json!(f32::from_bits(slot as u32)),
            VT_R8 => json!(f64::from_bits(slot)),
            VT_UNKNOWN if slot != 0 => {
                let unk = windows::core::IUnknown::from_raw(slot as _);
                unk.cast::<IWbemClassObject>().ok().and_then(|o| object(&o).ok()).map(Value::Object).unwrap_or(Value::Null)
            }
            _ => Value::Null,
        });
    }
    Value::Array(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cim_dates() {
        assert_eq!(cim_date("20240524030000.000000+180"), "2024-05-24T03:00:00+180");
        assert_eq!(cim_date("00000001020304.000000:000"), "00000001020304.000000:000");
    }

    #[test]
    fn reads_this_pc() {
        let os = Wmi::open(r"root\cimv2").unwrap().query("SELECT * FROM Win32_OperatingSystem").unwrap();
        assert_eq!(os.len(), 1);
        assert!(os[0].u("TotalVisibleMemorySize").unwrap() > 1_000_000);
        assert!(os[0].date("InstallDate").is_some());
        assert!(Wmi::open(r"root\cimv2").unwrap().query("SELECT * FROM NoSuchClass").is_err());
    }
}
