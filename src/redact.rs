//! Privacy Shield: takes out what identifies a person or this exact PC before
//! anything leaves CORE through the clipboard or a file.
//!
//! Three nets, from exact to general: values the collectors marked as private
//! (searched for everywhere), property names that always hold private data, and
//! patterns such as MAC addresses and user folders.
use crate::model::{Report, Row, Section, Sens};
use regex_lite::{Captures, Regex};
use serde::Serialize;
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Hidden {
    pub kind: Sens,
    pub label: &'static str,
    pub count: usize,
}

const KINDS: [Sens; 7] = [Sens::Serial, Sens::Mac, Sens::Ip, Sens::Host, Sens::User, Sens::Id, Sens::Ssid];

pub fn label(s: Sens) -> &'static str {
    match s {
        Sens::Serial => "Serial numbers",
        Sens::Mac => "MAC addresses",
        Sens::Ip => "IP addresses",
        Sens::Host => "PC and network name",
        Sens::User => "User name, email and user folders",
        Sens::Id => "Product key, Machine GUID and device IDs",
        Sens::Ssid => "Wi-Fi names",
    }
}

/// What the shield covers, for the interface.
pub fn labels() -> Vec<&'static str> {
    KINDS.iter().map(|k| label(*k)).collect()
}

fn mark(s: Sens) -> &'static str {
    match s {
        Sens::Serial => "[serial hidden]",
        Sens::Mac => "[MAC hidden]",
        Sens::Ip => "[IP hidden]",
        Sens::Host => "[PC name hidden]",
        Sens::User => "[user hidden]",
        Sens::Id => "[ID hidden]",
        Sens::Ssid => "[Wi-Fi name hidden]",
    }
}

/// Properties that are private whatever they contain.
fn private_key(k: &str) -> Option<Sens> {
    Some(match k.to_ascii_lowercase().replace([' ', '_'], "").as_str() {
        "serialnumber" | "serial" | "adapterserialnumber" | "fruid" | "uniqueid" | "assettag" | "smbiosassettag" | "serialtext" => Sens::Serial,
        "productid4" | "productid" | "digitalproductid" | "digitalproductid4" | "machineguid" | "uuid" | "buildguidex" | "signature" => Sens::Id,
        "registeredowner" | "registereduser" | "registeredorganization" | "primaryownername" | "primaryownercontact" | "username" => Sens::User,
        "csname" | "dnshostname" | "systemname" | "hostname" | "computername" | "domain" | "workgroup" | "suffix" => Sens::Host,
        "mac" | "networkaddresses" | "permanentaddress" | "macaddress" | "physicaladdress" | "bssid" => Sens::Mac,
        "ipv4" | "ipv6" | "gateways" | "dns" | "dhcpserver" | "ipaddress" => Sens::Ip,
        "ssid" => Sens::Ssid,
        _ => return None,
    })
}

/// GUIDs that are the same on every PC, so hiding them would only remove information.
const PUBLIC_GUIDS: [&str; 16] = [
    "00000000-0000-0000-0000-000000000000",
    "00000000-0000-0000-ffff-ffffffffffff",
    "ffffffff-ffff-ffff-ffff-ffffffffffff",
    // Power plans
    "381b4222-f694-41f0-9685-ff5bb260df2e",
    "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
    "a1841308-3541-4fab-bc81-f71556f20b4a",
    "e9a42b02-d5df-448d-aa00-03f14749eb61",
    // Partition types
    "c12a7328-f81f-11d2-ba4b-00a0c93ec93b",
    "e3c9e316-0b5c-4db8-817d-f92df00215ae",
    "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7",
    "de94bba4-06d1-4d40-a16a-bfd50179d6ac",
    // Device interface classes, Device Guard, Defender
    "e6f07b5f-ee97-4a90-b076-33f57bf4eaa7",
    "53f56307-b6bf-11d0-94f2-00a0c91efb8b",
    "4ff40742-2649-41b8-bdd1-e80fad1cce80",
    "d68ddc3a-831f-4fae-9e44-da132c1acf46",
    "36fc9e60-c465-11cf-8056-444553540000",
];

fn public_guid(g: &str) -> bool {
    let g = g.to_ascii_lowercase();
    // Every device setup class made by Microsoft shares this tail
    PUBLIC_GUIDS.contains(&g.as_str()) || g.ends_with("-11ce-bfc1-08002be10318") || g.ends_with("-11d0-bc62-00aa004d8ae8")
}

/// Names so ordinary that they are only hidden inside a path or a network name.
const COMMON: [&str; 28] = [
    "admin", "administrator", "user", "users", "owner", "guest", "home", "office", "work", "default", "public", "test", "gaming", "gamer", "desktop", "laptop",
    "windows", "microsoft", "intel", "nvidia", "amd", "asus", "msi", "dell", "computer", "server", "main", "studio",
];

struct Known {
    lower: String,
    kind: Sens,
    whole: bool,
    path_only: bool,
}

struct Pattern {
    re: Regex,
    kind: Sens,
    /// Only this capture group is private. 0 means the whole match.
    group: usize,
}

pub struct Shield {
    known: Vec<Known>,
    patterns: Vec<Pattern>,
    guid: Regex,
    counts: RefCell<BTreeMap<Sens, usize>>,
}

impl Shield {
    pub fn new(reports: &[Report]) -> Shield {
        let mut s = Shield::empty();
        for r in reports.iter().flat_map(|r| r.sections.iter()).flat_map(|s| s.rows.iter()) {
            if let (Some(kind), Some(v)) = (r.sens, &r.v) {
                s.learn(kind, v);
            }
        }
        for k in ["COMPUTERNAME", "USERNAME", "USERPROFILE"] {
            let Ok(v) = std::env::var(k) else { continue };
            let v = v.rsplit(['\\', '/']).next().unwrap_or("").to_string();
            s.learn(if k == "COMPUTERNAME" { Sens::Host } else { Sens::User }, &v);
        }
        s.finish();
        s
    }

    fn empty() -> Shield {
        let p = |re: &str, kind, group| Pattern { re: Regex::new(re).expect("fixed pattern"), kind, group };
        Shield {
            known: vec![],
            patterns: vec![
                p(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", Sens::User, 0),
                p(r#"(?i)\b[A-Z]:[\\/]+Users[\\/]+([^\\/"<>|:*?\r\n]+)"#, Sens::User, 1),
                p(r"\bS-1-5-21-\d+-\d+-\d+(?:-\d+)?", Sens::Id, 0),
                p(r"(?i)\b[0-9A-F]{2}(?:[:-][0-9A-F]{2}){5,7}\b", Sens::Mac, 0),
                p(r"(?i)(?:DEV_|BLUETOOTHDEVICE_|&)([0-9A-F]{12})(?:$|[\\_&])", Sens::Mac, 1),
                p(r"\b[A-Z0-9]{5}(?:-[A-Z0-9]{5}){4}\b", Sens::Id, 0),
                p(r"\b\d{5}-\d{5}-\d{5}-[A-Z0-9]{5}\b", Sens::Id, 0),
                p(r"\b(?:192\.168|169\.254|172\.(?:1[6-9]|2\d|3[01]))\.\d{1,3}\.\d{1,3}\b", Sens::Ip, 0),
                p(r"(?i)\b(?:fe80|fec0|fd[0-9a-f]{2}|fc[0-9a-f]{2}|2[0-9a-f]{3}):[0-9a-f:]*:[0-9a-f]{1,4}\b", Sens::Ip, 0),
                // The last part of a device path is a real serial number unless Windows made it up, which it marks with "&"
                p(r"(?i)^(?:USB|PCI|BTHENUM|BTHLE|USB4)\\[^\\]+\\([^\\&]{4,})$", Sens::Serial, 1),
                p(r"(?i)^USBSTOR\\[^\\]+\\([^\\&]{4,})&\d+$", Sens::Serial, 1),
                p(r"(?i)\\\\\?\\(?:usb|usbstor|pci)#[^#]+#([^#&]{4,})(?:&\d+)?#", Sens::Serial, 1),
                // "Anna's AirPods" as a device name
                p(r"^([^\s\\/:]{2,30})['’]s [^\\/:.]{1,30}$", Sens::User, 1),
            ],
            guid: Regex::new(r"(?i)\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b").expect("fixed pattern"),
            counts: RefCell::default(),
        }
    }

    fn learn(&mut self, kind: Sens, value: &str) {
        for part in value.split(", ") {
            let part = part.trim();
            let mut forms = vec![part.to_string()];
            match kind {
                Sens::Ip => forms = vec![part.split('/').next().unwrap_or("").to_string()],
                Sens::Mac => forms.extend([part.replace([':', '-'], ""), part.replace(':', "-")]),
                _ => {}
            }
            for f in forms {
                let lower = f.to_lowercase();
                let common = COMMON.contains(&lower.as_str());
                let name = matches!(kind, Sens::Host | Sens::User);
                // A two-letter name would eat half of every sentence
                let path_only = name && (common || lower.chars().count() < 4);
                if lower.chars().count() < 2 || (!name && lower.len() < 4) || lower == "workgroup" {
                    continue;
                }
                let whole = !matches!(kind, Sens::Serial | Sens::Mac) || lower.len() < 8;
                self.known.push(Known { lower, kind, whole, path_only });
            }
        }
    }

    fn finish(&mut self) {
        self.known.sort_by(|a, b| b.lower.len().cmp(&a.lower.len()).then(a.lower.cmp(&b.lower)));
        self.known.dedup_by(|a, b| a.lower == b.lower);
    }

    fn count(&self, k: Sens) -> &'static str {
        *self.counts.borrow_mut().entry(k).or_default() += 1;
        mark(k)
    }

    /// What was hidden so far, by kind.
    pub fn hidden(&self) -> Vec<Hidden> {
        let c = self.counts.borrow();
        KINDS.iter().filter_map(|k| Some(Hidden { kind: *k, label: label(*k), count: *c.get(k)? })).collect()
    }

    pub fn text(&self, s: &str) -> String {
        let mut out = s.to_string();
        for k in &self.known {
            out = self.replace_known(out, k);
        }
        for p in &self.patterns {
            if p.re.is_match(&out) {
                out = p.re.replace_all(&out, |c: &Captures| self.swap(c, p)).into_owned();
            }
        }
        if self.guid.is_match(&out) {
            out = self.guid.replace_all(&out, |c: &Captures| if public_guid(&c[0]) { c[0].to_string() } else { self.count(Sens::Id).to_string() }).into_owned();
        }
        out
    }

    fn swap(&self, c: &Captures, p: &Pattern) -> String {
        let all = &c[0];
        let Some(g) = c.get(p.group).filter(|g| !g.as_str().starts_with('[')) else { return all.to_string() };
        if p.kind == Sens::User && matches!(g.as_str().to_ascii_lowercase().as_str(), "public" | "default" | "all users" | "default user") {
            return all.to_string();
        }
        let start = g.start() - c.get(0).map_or(0, |m| m.start());
        format!("{}{}{}", &all[..start], self.count(p.kind), &all[start + g.as_str().len()..])
    }

    fn replace_known(&self, s: String, k: &Known) -> String {
        let low = s.to_lowercase();
        // Lower-casing can change the length of exotic letters. Then positions no longer match
        if low.len() != s.len() || !low.contains(&k.lower) {
            return s;
        }
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        let slash = |c: Option<char>| c.is_some_and(|c| matches!(c, '\\' | '/'));
        let (mut out, mut from) = (String::new(), 0);
        for (i, m) in low.match_indices(&k.lower) {
            let (before, after) = (s[..i].chars().next_back(), s[i + m.len()..].chars().next());
            let fits = !k.whole || !(word(before) || word(after));
            if i < from || !fits || (k.path_only && !slash(before) && !(k.kind == Sens::Host && slash(after))) {
                continue;
            }
            out.push_str(&s[from..i]);
            out.push_str(self.count(k.kind));
            from = i + m.len();
        }
        out.push_str(&s[from..]);
        out
    }

    pub fn row(&self, r: &Row) -> Row {
        let v = match (&r.v, r.sens) {
            (Some(v), Some(Sens::Host)) if v.to_lowercase().contains("workgroup") => Some(v.clone()),
            (Some(_), Some(kind)) => Some(self.count(kind).to_string()),
            (Some(v), None) => Some(self.text(v)),
            (None, _) => None,
        };
        Row { k: self.text(&r.k), v, note: r.note.as_deref().map(|n| self.text(n)), ..r.clone() }
    }

    pub fn section(&self, s: &Section) -> Section {
        Section {
            title: self.text(&s.title),
            sub: s.sub.as_deref().map(|t| self.text(t)),
            note: s.note.as_deref().map(|t| self.text(t)),
            rows: s.rows.iter().map(|r| self.row(r)).collect(),
            folded: s.folded,
        }
    }

    pub fn json(&self, v: &Value) -> Value {
        self.walk(None, v)
    }

    fn walk(&self, key: Option<&str>, v: &Value) -> Value {
        if let Some(kind) = key.and_then(private_key) {
            return self.blank(kind, v);
        }
        match v {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.walk(key, x)).collect()),
            Value::Object(o) => {
                let o = self.firmware(o);
                Value::Object(o.iter().map(|(k, x)| (self.text(k), self.walk(Some(k), x))).collect())
            }
            _ => v.clone(),
        }
    }

    fn blank(&self, kind: Sens, v: &Value) -> Value {
        match v {
            Value::Null | Value::Bool(_) => v.clone(),
            Value::String(s) if s.trim().is_empty() || s.eq_ignore_ascii_case("workgroup") => v.clone(),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.blank(kind, x)).collect()),
            Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), self.blank(kind, x))).collect()),
            _ => Value::String(self.count(kind).to_string()),
        }
    }

    /// Firmware records keep serial numbers in numbered strings, and record 1 holds
    /// a UUID that many boards build from the network card's MAC address.
    fn firmware(&self, o: &Map<String, Value>) -> Map<String, Value> {
        let mut o = o.clone();
        let (Some(kind), Some(bytes)) = (o.get("type").and_then(Value::as_u64), o.get("bytes").and_then(Value::as_str).map(String::from)) else { return o };
        let at = |i: usize| bytes.get(i * 2..i * 2 + 2).and_then(|h| usize::from_str_radix(h, 16).ok()).unwrap_or(0);
        let fields: &[usize] = match kind {
            1 => &[7],
            2 => &[7, 8],
            3 => &[7, 8],
            4 => &[0x20, 0x21],
            17 => &[0x18, 0x19],
            _ => &[],
        };
        let secret: Vec<usize> = fields.iter().map(|&f| at(f)).filter(|&n| n > 0).collect();
        if let Some(Value::Array(s)) = o.get_mut("strings") {
            for n in secret {
                if let Some(x) = s.get_mut(n - 1).filter(|x| x.as_str().is_some_and(|t| crate::util::clean(t).is_some())) {
                    *x = Value::String(self.count(Sens::Serial).into());
                }
            }
        }
        if kind == 1 && bytes.len() >= 48 {
            o.insert("bytes".into(), Value::String(format!("{}{}{}", &bytes[..16], self.count(Sens::Id), &bytes[48..])));
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shield() -> Shield {
        let row = |k: &str, v: &str, s| Row::new(k, v).sens(s);
        let r = Report {
            id: "overview",
            title: "Overview",
            sections: vec![Section::new(
                "x",
                vec![
                    row("Device name", "NEPTUNE", Sens::Host),
                    row("User", "anna", Sens::User),
                    row("Serial", "S5GXNX0T", Sens::Serial),
                    row("Short", "77A1", Sens::Serial),
                    row("MAC", "02:00:5E:10:A0:B1", Sens::Mac),
                    row("IP", "192.168.1.5/24, 81.2.69.160", Sens::Ip),
                    row("DNS", "2001:db8:80::211", Sens::Ip),
                    row("Wi-Fi", "Blue House 5G", Sens::Ssid),
                ],
            )],
            ms: 0,
            error: None,
            raw: Default::default(),
        };
        let mut s = Shield::empty();
        for r in &r.sections[0].rows {
            s.learn(r.sens.unwrap(), r.v.as_ref().unwrap());
        }
        s.finish();
        s
    }

    #[test]
    fn hides_private_text() {
        let s = shield();
        for (from, to) in [
            (r#""C:\Users\anna\AppData\Local\App.exe" --x"#, r#""C:\Users\[user hidden]\AppData\Local\App.exe" --x"#),
            (r"C:\Users\Someone Else\Desktop", r"C:\Users\[user hidden]\Desktop"),
            (r"C:\ProgramData\anna\Discord", r"C:\ProgramData\[user hidden]\Discord"),
            (r"C:\Users\Public\Desktop", r"C:\Users\Public\Desktop"),
            (r"NEPTUNE\anna", r"[PC name hidden]\[user hidden]"),
            ("neptune", "[PC name hidden]"),
            ("neptunes", "neptunes"),
            ("someone@example.com", "[user hidden]"),
            ("eui.S5GXNX0Tffff", "eui.[serial hidden]ffff"),
            ("77A1", "[serial hidden]"),
            ("0x77A1F0", "0x77A1F0"),
            ("02005e10a0b1", "[MAC hidden]"),
            ("02-00-5E-10-A0-B1", "[MAC hidden]"),
            ("00:11:22:33:44:55", "[MAC hidden]"),
            ("81.2.69.160 and 192.168.1.50", "[IP hidden] and [IP hidden]"),
            ("fe80::1234:5678:9abc:def0", "[IP hidden]"),
            ("2001:db8:80::211", "[IP hidden]"),
            ("on Blue House 5G now", "on [Wi-Fi name hidden] now"),
            ("00331-10000-00001-AA123", "[ID hidden]"),
            ("ABCDE-12345-FGHIJ-67890-KLMNO", "[ID hidden]"),
            ("{0f1e2d3c-4b5a-4678-9abc-def012345678}", "{[ID hidden]}"),
            ("Task-S-1-5-21-1111111111-222222222-333333333-1001", "Task-[ID hidden]"),
            (r"PCI\VEN_10DE&DEV_2D05&REV_A1\0123456789ABCDEF00", r"PCI\VEN_10DE&DEV_2D05&REV_A1\[serial hidden]"),
            (r"USBSTOR\DISK&VEN_X&PROD_Y\1234567B89A0&0", r"USBSTOR\DISK&VEN_X&PROD_Y\[serial hidden]&0"),
            (r"\\?\usbstor#disk&ven_x#1234567b89a0&0#{53f56307-b6bf-11d0-94f2-00a0c91efb8b}", r"\\?\usbstor#disk&ven_x#[serial hidden]&0#{53f56307-b6bf-11d0-94f2-00a0c91efb8b}"),
            (r"BTHENUM\DEV_02005E20C0D2\7&1&0", r"BTHENUM\DEV_[MAC hidden]\7&1&0"),
            ("Maria's AirPods Pro", "[user hidden]'s AirPods Pro"),
        ] {
            assert_eq!(s.text(from), to);
        }
        assert!(s.hidden().iter().any(|h| h.kind == Sens::Mac && h.count >= 3));
    }

    #[test]
    fn leaves_ordinary_values_alone() {
        let s = shield();
        for t in [
            "10.0.26100.10068",
            "10.1.1.45",
            "32.0.16.1088",
            "98.06.40.40.42",
            "PCIe 4.0 x8",
            r"PCI\VEN_8086&DEV_460D&SUBSYS_86941043&REV_05\3&11583659&0&08",
            r"USB\ROOT_HUB30\4&6970116&0&0",
            "{4d36e968-e325-11ce-bfc1-08002be10318}\\0000",
            "{8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c}",
            "23 Dec 2026, 00:31",
            "AX4U36008G18I-BBKD35",
            "2026-12-21T00:12:15+180",
            "If it does not start, wait. The board's manual explains it.",
            "Standard user",
            "WORKGROUP",
        ] {
            assert_eq!(s.text(t), t);
        }
        assert!(s.hidden().is_empty());
    }

    #[test]
    fn common_names_are_only_hidden_in_paths() {
        let mut s = Shield::empty();
        s.learn(Sens::User, "user");
        s.learn(Sens::Host, "PC");
        s.finish();
        assert_eq!(s.text("Standard user on this PC"), "Standard user on this PC");
        assert_eq!(s.text(r"PC\user"), r"[PC name hidden]\[user hidden]");
        assert_eq!(s.text(r"\\PC\root"), r"\\[PC name hidden]\root");
    }

    #[test]
    fn walks_json() {
        let s = shield();
        let v = s.json(&json!({
            "SerialNumber": "abc", "Signature": 123456789, "NetworkAddresses": ["001122334455"], "dns": ["192.0.2.53"], "Workgroup": "WORKGROUP",
            "Domain": "corp.example", "ok": "fine", "none": null, "SSID": null, "nested": { "id": "USB\\VID_1&PID_2\\ABCD1234" }, "S5GXNX0T": 1,
            "fw": { "type": 1, "bytes": "011b0100010203040011223344556677889902005e10a0b1060506", "strings": ["ASUS", "Name", "V1", "REALSERIAL9", "SKU"] }
        }));
        assert_eq!(v["SerialNumber"], "[serial hidden]");
        assert_eq!(v["Signature"], "[ID hidden]");
        assert_eq!(v["NetworkAddresses"][0], "[MAC hidden]");
        assert_eq!((&v["dns"][0], &v["Workgroup"], &v["Domain"]), (&json!("[IP hidden]"), &json!("WORKGROUP"), &json!("[PC name hidden]")));
        assert_eq!((&v["ok"], &v["none"], &v["SSID"]), (&json!("fine"), &Value::Null, &Value::Null));
        assert_eq!(v["nested"]["id"], "USB\\VID_1&PID_2\\[serial hidden]");
        assert!(v.get("[serial hidden]").is_some());
        assert_eq!(v["fw"]["bytes"], "011b010001020304[ID hidden]060506");
        assert_eq!((&v["fw"]["strings"][0], &v["fw"]["strings"][3]), (&json!("ASUS"), &json!("[serial hidden]")));
    }
}
