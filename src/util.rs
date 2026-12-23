//! Small formatting and date helpers shared by every collector.
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_unix() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Seconds to add to UTC to get the PC's local time.
pub fn local_offset() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut tz = TIME_ZONE_INFORMATION::default();
    let mode = unsafe { GetTimeZoneInformation(&mut tz) };
    let extra = match mode {
        1 => tz.StandardBias,
        2 => tz.DaylightBias,
        _ => 0,
    };
    -((tz.Bias + extra) as i64) * 60
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Date {
    pub y: i64,
    pub m: u32,
    pub d: u32,
}

impl Date {
    pub fn new(y: i64, m: u32, d: u32) -> Option<Date> {
        ((1980..=2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d)).then_some(Date { y, m, d })
    }

    pub fn from_unix(t: i64) -> Date {
        let (y, m, d) = civil_from_days(t.div_euclid(86400));
        Date { y, m, d }
    }

    pub fn from_filetime(ft: u64) -> Date {
        Date::from_unix(filetime_to_unix(ft))
    }

    /// Accepts "2024-05-24...", "20240524..." and "05/24/2024".
    pub fn parse(s: &str) -> Option<Date> {
        let s = s.trim();
        let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 8 {
            return Date::new(digits[..4].parse().ok()?, digits[4..6].parse().ok()?, digits[6..8].parse().ok()?);
        }
        let p: Vec<&str> = s.split(['-', '/', 'T', ' ']).collect();
        if p.len() < 3 {
            return None;
        }
        if p[0].len() == 4 {
            Date::new(p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?)
        } else {
            let y: i64 = p[2].parse().ok()?;
            let y = if y < 100 { y + if y >= 80 { 1900 } else { 2000 } } else { y };
            Date::new(y, p[0].parse().ok()?, p[1].parse().ok()?)
        }
    }

    pub fn age_days(&self) -> i64 {
        (now_unix() + local_offset()).div_euclid(86400) - days_from_civil(self.y, self.m, self.d)
    }

    pub fn iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }

    pub fn pretty(&self) -> String {
        format!("{} {} {}", self.d, MONTHS[(self.m - 1) as usize], self.y)
    }

    /// "24 May 2024 (2 years, 7 months ago)"
    pub fn with_age(&self) -> String {
        let a = self.age_days();
        if a < 0 {
            self.pretty()
        } else {
            format!("{} ({} ago)", self.pretty(), age(a))
        }
    }
}

pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, (doy - (153 * mp + 2) / 5 + 1) as u32)
}

pub fn filetime_to_unix(ft: u64) -> i64 {
    (ft / 10_000_000) as i64 - 11_644_473_600
}

/// "23 Dec 2026, 00:31" in local time.
pub fn local_time(unix: i64) -> String {
    let t = unix + local_offset();
    let s = t.rem_euclid(86400);
    format!("{}, {:02}:{:02}", Date::from_unix(t).pretty(), s / 3600, s % 3600 / 60)
}

fn plural(n: i64, unit: &str) -> String {
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

pub fn age(days: i64) -> String {
    if days < 1 {
        return "today".into();
    }
    if days < 45 {
        return plural(days, "day");
    }
    let months = (days as f64 / 30.44).round() as i64;
    if months < 24 {
        return plural(months, "month");
    }
    let (y, m) = (months / 12, months % 12);
    if m == 0 { plural(y, "year") } else { format!("{}, {}", plural(y, "year"), plural(m, "month")) }
}

pub fn duration(secs: u64) -> String {
    let (d, h, m) = ((secs / 86400) as i64, (secs % 86400 / 3600) as i64, (secs % 3600 / 60) as i64);
    if d > 0 {
        format!("{}, {}", plural(d, "day"), plural(h, "hour"))
    } else if h > 0 {
        format!("{}, {}", plural(h, "hour"), plural(m, "minute"))
    } else {
        plural(m, "minute")
    }
}

fn trim_num(v: f64, digits: usize) -> String {
    let s = format!("{v:.digits$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// Binary units, the way Windows itself shows sizes.
pub fn bytes(n: u64) -> String {
    const K: f64 = 1024.0;
    let v = n as f64;
    if v >= K.powi(4) {
        format!("{} TB", trim_num(v / K.powi(4), 2))
    } else if v >= K.powi(3) {
        format!("{} GB", trim_num(v / K.powi(3), 1))
    } else if v >= K.powi(2) {
        format!("{} MB", trim_num(v / K.powi(2), if v < 10.0 * K * K { 2 } else { 0 }))
    } else if v >= K {
        format!("{} KB", trim_num(v / K, 0))
    } else {
        format!("{n} B")
    }
}

/// Decimal units, the way drives are sold.
pub fn bytes_marketing(n: u64) -> String {
    let v = n as f64;
    if v >= 999.5e9 {
        format!("{} TB", trim_num(v / 1e12, 1))
    } else if v >= 1e9 {
        format!("{} GB", trim_num(v / 1e9, if v < 10e9 { 1 } else { 0 }))
    } else {
        format!("{} MB", trim_num(v / 1e6, 0))
    }
}

pub fn bits_per_sec(n: u64) -> String {
    let v = n as f64;
    if v >= 1e9 {
        format!("{} Gbps", trim_num(v / 1e9, 1))
    } else if v >= 1e6 {
        format!("{} Mbps", trim_num(v / 1e6, 1))
    } else {
        format!("{} Kbps", trim_num(v / 1e3, 0))
    }
}

pub fn ghz(mhz: u32) -> String {
    format!("{:.2} GHz", mhz as f64 / 1000.0)
}

pub fn hz(v: f64) -> String {
    if (v - v.round()).abs() < 0.02 { format!("{} Hz", v.round() as i64) } else { format!("{v:.2} Hz") }
}

/// 1234567 -> "1,234,567"
pub fn commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Drops the filler text OEMs leave in firmware tables.
pub fn clean(s: &str) -> Option<String> {
    let t = s.trim().trim_matches('\0').trim();
    let low = t.to_ascii_lowercase();
    const JUNK: [&str; 17] = [
        "to be filled by o.e.m.", "to be filled by oem", "default string", "system product name", "system version",
        "system manufacturer", "system serial number", "not specified", "not available", "unknown", "none", "n/a",
        "9876543210", "0123456789", "sku", "undefined", "empty",
    ];
    let filler = t.chars().all(|c| matches!(c, '0' | ' ' | '.' | '-' | 'F' | 'f')) && t.len() > 3;
    (!t.is_empty() && !JUNK.contains(&low.as_str()) && !filler).then(|| t.to_string())
}

pub fn utf16z(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Reads a NUL-terminated UTF-16 pointer.
///
/// # Safety
/// `p` must be null or point at a NUL-terminated UTF-16 string.
pub unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

pub fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}
pub fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}
pub fn u64_at(d: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(d.get(o..o + 8)?.try_into().ok()?))
}

pub fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        for t in [0i64, 951_782_400, 1_709_164_800, 1_797_974_037] {
            let d = Date::from_unix(t);
            assert_eq!(days_from_civil(d.y, d.m, d.d), t.div_euclid(86400));
        }
        assert_eq!(Date::parse("20240524000000.000000+000").unwrap().iso(), "2024-05-24");
        assert_eq!(Date::parse("05/24/2024").unwrap().iso(), "2024-05-24");
        assert_eq!(Date::parse("2026-07-22T00:00:00Z").unwrap().pretty(), "22 Jul 2026");
        assert!(Date::parse("garbage").is_none());
    }

    #[test]
    fn sizes() {
        assert_eq!(bytes(8_589_934_592), "8 GB");
        assert_eq!(bytes(506_775_728_128), "472 GB");
        assert_eq!(bytes_marketing(512_110_190_592), "512 GB");
        assert_eq!(bytes_marketing(1_000_204_886_016), "1 TB");
        assert_eq!(bytes(1_310_720), "1.25 MB");
        assert_eq!(bits_per_sec(100_000_000), "100 Mbps");
        assert_eq!(bits_per_sec(2_500_000_000), "2.5 Gbps");
        assert_eq!(commas(59902), "59,902");
        assert_eq!(hz(143.996), "144 Hz");
        assert_eq!(hz(59.94), "59.94 Hz");
    }

    #[test]
    fn oem_filler_is_dropped() {
        assert_eq!(clean("To Be Filled By O.E.M."), None);
        assert_eq!(clean("  00000000 "), None);
        assert_eq!(clean("PRIME H610M-K D4 ARGB").as_deref(), Some("PRIME H610M-K D4 ARGB"));
    }
}
