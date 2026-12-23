//! The SMBIOS table exactly as the firmware published it.
use crate::util::{clean, u16_at, u32_at, u64_at};
use serde_json::{json, Value};
use std::sync::OnceLock;
use windows::Win32::System::SystemInformation::{GetSystemFirmwareTable, FIRMWARE_TABLE_PROVIDER};

#[derive(Clone, Debug)]
pub struct Rec {
    pub kind: u8,
    pub handle: u16,
    pub data: Vec<u8>,
    pub strings: Vec<String>,
}

impl Rec {
    pub fn u8(&self, o: usize) -> Option<u8> {
        self.data.get(o).copied()
    }
    pub fn u16(&self, o: usize) -> Option<u16> {
        u16_at(&self.data, o)
    }
    pub fn u32(&self, o: usize) -> Option<u32> {
        u32_at(&self.data, o)
    }
    pub fn u64(&self, o: usize) -> Option<u64> {
        u64_at(&self.data, o)
    }
    /// String field with OEM filler removed.
    pub fn text(&self, o: usize) -> Option<String> {
        let i = self.u8(o)? as usize;
        clean(self.strings.get(i.checked_sub(1)?)?)
    }
    pub fn json(&self) -> Value {
        json!({ "type": self.kind, "handle": format!("0x{:04X}", self.handle), "bytes": crate::util::hex(&self.data), "strings": self.strings })
    }
}

pub struct Table {
    pub version: String,
    pub records: Vec<Rec>,
}

impl Table {
    pub fn of(&self, kind: u8) -> impl Iterator<Item = &Rec> {
        self.records.iter().filter(move |r| r.kind == kind)
    }
    pub fn first(&self, kind: u8) -> Option<&Rec> {
        self.of(kind).next()
    }
    pub fn raw(&self, kind: u8) -> Value {
        Value::Array(self.of(kind).map(Rec::json).collect())
    }
}

pub fn parse(d: &[u8]) -> Vec<Rec> {
    let (mut i, mut out) = (0, vec![]);
    while i + 4 <= d.len() {
        let (kind, len) = (d[i], d[i + 1] as usize);
        if len < 4 || i + len > d.len() {
            break;
        }
        let strings_at = i + len;
        let Some(end) = d[strings_at..].windows(2).position(|w| w == [0, 0]).map(|p| strings_at + p) else { break };
        let strings = d[strings_at..end]
            .split(|&b| b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| s.iter().map(|&b| b as char).collect::<String>().trim().to_string())
            .collect();
        out.push(Rec { kind, handle: u16_at(d, i + 2).unwrap_or(0), data: d[i..i + len].to_vec(), strings });
        i = end + 2;
        if kind == 127 {
            break;
        }
    }
    out
}

/// The firmware table cannot change while Windows runs, so it is read once.
pub fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| unsafe {
        let sig = FIRMWARE_TABLE_PROVIDER(u32::from_be_bytes(*b"RSMB"));
        let n = GetSystemFirmwareTable(sig, 0, None) as usize;
        let mut b = vec![0u8; n];
        if n < 8 || GetSystemFirmwareTable(sig, 0, Some(&mut b)) as usize != n {
            return Table { version: String::new(), records: vec![] };
        }
        Table { version: format!("{}.{}", b[1], b[2]), records: parse(&b[8..]) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_records_with_and_without_strings() {
        let d = [
            &[9u8, 6, 1, 0, 1, 2][..], b"SLOT1\0second\0\0", // two strings
            &[4u8, 4, 2, 0, 0, 0][..],                       // no strings: just the double NUL
            &[127u8, 4, 3, 0, 0, 0][..],
        ]
        .concat();
        let r = parse(&d);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].text(4).as_deref(), Some("SLOT1"));
        assert_eq!(r[0].text(5).as_deref(), Some("second"));
        assert_eq!(r[1].text(1), None);
    }

    #[test]
    fn survives_truncated_tables() {
        assert!(parse(&[17, 200, 0, 0, 1]).is_empty());
        assert!(parse(&[17, 4, 0, 0, b'a']).is_empty());
        assert!(parse(&[]).is_empty());
    }
}
