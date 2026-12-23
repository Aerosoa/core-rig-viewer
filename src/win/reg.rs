//! Read-only registry access.
use crate::util::{utf16z, wide};
use serde_json::{json, Map, Value};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Registry::*;

#[derive(Clone, Copy)]
pub enum Root {
    Machine,
    User,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Str(String),
    Multi(Vec<String>),
    U32(u32),
    U64(u64),
    Bin(Vec<u8>),
}

impl Val {
    pub fn str(&self) -> Option<&str> {
        if let Val::Str(s) = self { Some(s) } else { None }
    }
    pub fn u32(&self) -> Option<u32> {
        match self {
            Val::U32(v) => Some(*v),
            Val::U64(v) => u32::try_from(*v).ok(),
            Val::Str(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn bin(&self) -> Option<&[u8]> {
        if let Val::Bin(b) = self { Some(b) } else { None }
    }
    pub fn json(&self) -> Value {
        match self {
            Val::Str(s) => json!(s),
            Val::Multi(v) => json!(v),
            Val::U32(v) => json!(v),
            Val::U64(v) => json!(v),
            Val::Bin(b) if b.len() > 256 => json!(format!("<{} bytes>", b.len())),
            Val::Bin(b) => json!(crate::util::hex(b)),
        }
    }
}

pub struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

impl Key {
    pub fn open(root: Root, path: &str) -> Option<Key> {
        let r = match root {
            Root::Machine => HKEY_LOCAL_MACHINE,
            Root::User => HKEY_CURRENT_USER,
        };
        let mut h = HKEY::default();
        unsafe {
            RegOpenKeyExW(r, PCWSTR(wide(path).as_ptr()), None, KEY_READ | KEY_WOW64_64KEY, &mut h).ok().ok()?;
        }
        Some(Key(h))
    }

    pub fn get(&self, name: &str) -> Option<Val> {
        let n = wide(name);
        let (mut t, mut len) = (REG_VALUE_TYPE(0), 0u32);
        unsafe {
            RegQueryValueExW(self.0, PCWSTR(n.as_ptr()), None, Some(&mut t), None, Some(&mut len)).ok().ok()?;
            let mut b = vec![0u8; len as usize + 2];
            len = b.len() as u32;
            RegQueryValueExW(self.0, PCWSTR(n.as_ptr()), None, Some(&mut t), Some(b.as_mut_ptr()), Some(&mut len))
                .ok()
                .ok()?;
            b.truncate(len as usize);
            Some(decode(t.0, &b))
        }
    }

    pub fn values(&self) -> Vec<(String, Val)> {
        let mut out = vec![];
        for i in 0.. {
            let (mut name, mut n) = ([0u16; 512], 512u32);
            let r = unsafe { RegEnumValueW(self.0, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None) };
            if r.is_err() {
                break;
            }
            let name = utf16z(&name[..n as usize]);
            if let Some(v) = self.get(&name) {
                out.push((name, v));
            }
        }
        out
    }

    pub fn subkeys(&self) -> Vec<String> {
        let mut out = vec![];
        for i in 0.. {
            let (mut name, mut n) = ([0u16; 512], 512u32);
            let r = unsafe { RegEnumKeyExW(self.0, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None) };
            if r.is_err() {
                break;
            }
            out.push(utf16z(&name[..n as usize]));
        }
        out
    }

    pub fn json(&self) -> Value {
        Value::Object(self.values().into_iter().map(|(k, v)| (k, v.json())).collect::<Map<_, _>>())
    }
}

fn decode(t: u32, b: &[u8]) -> Val {
    let w = || b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>();
    match t {
        1 | 2 => Val::Str(utf16z(&w())),
        7 => Val::Multi(w().split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()),
        4 if b.len() >= 4 => Val::U32(u32::from_le_bytes(b[..4].try_into().unwrap())),
        11 if b.len() >= 8 => Val::U64(u64::from_le_bytes(b[..8].try_into().unwrap())),
        _ => Val::Bin(b.to_vec()),
    }
}

pub fn get(root: Root, path: &str, name: &str) -> Option<Val> {
    Key::open(root, path)?.get(name)
}
pub fn string(root: Root, path: &str, name: &str) -> Option<String> {
    get(root, path, name)?.str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}
pub fn dword(root: Root, path: &str, name: &str) -> Option<u32> {
    get(root, path, name)?.u32()
}
pub fn exists(root: Root, path: &str) -> bool {
    Key::open(root, path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_types() {
        let s: Vec<u8> = "Hi\0".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(decode(1, &s), Val::Str("Hi".into()));
        let m: Vec<u8> = "a\0bc\0\0".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        assert_eq!(decode(7, &m), Val::Multi(vec!["a".into(), "bc".into()]));
        assert_eq!(decode(4, &[1, 0, 0, 0]), Val::U32(1));
        assert_eq!(decode(4, &[1]), Val::Bin(vec![1]));
    }

    #[test]
    fn reads_this_pc() {
        let p = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        assert!(string(Root::Machine, p, "CurrentBuild").unwrap().parse::<u32>().unwrap() > 7000);
        assert!(string(Root::Machine, p, "NoSuchValue").is_none());
    }
}
