//! Network adapters from IP Helper and their driver settings from the registry.
use super::reg::{self, Key, Root};
use crate::util::from_wide_ptr;
use serde::Serialize;
use std::net::{Ipv4Addr, Ipv6Addr};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::*;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Nic {
    pub guid: String,
    pub index: u32,
    pub name: String,
    pub description: String,
    pub if_type: u32,
    pub medium: i32,
    pub up: bool,
    pub media_connected: bool,
    pub hardware: bool,
    pub connector: bool,
    pub mac: Option<String>,
    pub mtu: Option<u32>,
    pub tx_bps: Option<u64>,
    pub rx_bps: Option<u64>,
    pub ipv4: Vec<String>,
    pub ipv6: Vec<String>,
    pub gateways: Vec<String>,
    pub dns: Vec<String>,
    pub dhcp: bool,
    pub dhcp_server: Option<String>,
    pub metric: Option<u32>,
    pub suffix: Option<String>,
    pub received: u64,
    pub sent: u64,
    pub errors: u64,
}

unsafe fn ip(a: &SOCKET_ADDRESS) -> Option<String> {
    let s = a.lpSockaddr.as_ref()?;
    match s.sa_family {
        AF_INET => {
            let v = &*(a.lpSockaddr as *const SOCKADDR_IN);
            Some(Ipv4Addr::from(v.sin_addr).to_string())
        }
        AF_INET6 => {
            let v = &*(a.lpSockaddr as *const SOCKADDR_IN6);
            Some(Ipv6Addr::from(v.sin6_addr).to_string())
        }
        _ => None,
    }
}

pub fn adapters() -> Vec<Nic> {
    unsafe {
        let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
        let mut size = 32 * 1024u32;
        let mut b: Vec<u64>;
        loop {
            b = vec![0; size as usize / 8 + 1];
            match GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(b.as_mut_ptr() as _), &mut size) {
                0 => break,
                111 if size < 4 << 20 => continue, // ERROR_BUFFER_OVERFLOW, size was updated
                _ => return vec![],
            }
        }
        let stats = table();
        let mut out = vec![];
        let mut p = b.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while let Some(a) = p.as_ref() {
            p = a.Next;
            if a.IfType == 24 {
                continue; // loopback
            }
            let mut n = Nic {
                guid: a.AdapterName.to_string().unwrap_or_default(),
                index: a.Anonymous1.Anonymous.IfIndex,
                name: from_wide_ptr(a.FriendlyName.0),
                description: from_wide_ptr(a.Description.0),
                if_type: a.IfType,
                up: a.OperStatus == IfOperStatusUp,
                mac: (a.PhysicalAddressLength == 6).then(|| {
                    a.PhysicalAddress[..6].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
                }),
                mtu: Some(a.Mtu).filter(|&m| m != u32::MAX && m > 0),
                tx_bps: Some(a.TransmitLinkSpeed).filter(|&v| v != u64::MAX && v > 0),
                rx_bps: Some(a.ReceiveLinkSpeed).filter(|&v| v != u64::MAX && v > 0),
                dhcp: a.Anonymous2.Flags & 4 != 0,
                dhcp_server: ip(&a.Dhcpv4Server),
                metric: Some(a.Ipv4Metric).filter(|&v| v > 0),
                suffix: Some(from_wide_ptr(a.DnsSuffix.0)).filter(|s| !s.is_empty()),
                ..Default::default()
            };
            let mut u = a.FirstUnicastAddress;
            while let Some(x) = u.as_ref() {
                if let Some(s) = ip(&x.Address) {
                    let s = format!("{s}/{}", x.OnLinkPrefixLength);
                    if s.contains(':') { n.ipv6.push(s) } else { n.ipv4.push(s) }
                }
                u = x.Next;
            }
            let mut g = a.FirstGatewayAddress;
            while let Some(x) = g.as_ref() {
                n.gateways.extend(ip(&x.Address));
                g = x.Next;
            }
            let mut d = a.FirstDnsServerAddress;
            while let Some(x) = d.as_ref() {
                n.dns.extend(ip(&x.Address));
                d = x.Next;
            }
            if let Some(s) = stats.iter().find(|s| s.index == n.index) {
                n.medium = s.medium;
                n.media_connected = s.media_connected;
                n.hardware = s.hardware;
                n.connector = s.connector;
                (n.received, n.sent, n.errors) = (s.received, s.sent, s.errors);
            }
            out.push(n);
        }
        out
    }
}

#[derive(Clone, Debug)]
pub struct IfStat {
    pub index: u32,
    pub medium: i32,
    pub media_connected: bool,
    pub hardware: bool,
    pub connector: bool,
    pub received: u64,
    pub sent: u64,
    pub errors: u64,
}

/// Interface counters, cheap enough to poll for live throughput.
pub fn table() -> Vec<IfStat> {
    unsafe {
        let mut t = std::ptr::null_mut();
        if GetIfTable2(&mut t).is_err() || t.is_null() {
            return vec![];
        }
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        let out = rows
            .iter()
            .map(|r| {
                let f = r.InterfaceAndOperStatusFlags._bitfield;
                IfStat {
                    index: r.InterfaceIndex,
                    medium: r.PhysicalMediumType.0,
                    media_connected: r.MediaConnectState.0 == 1,
                    hardware: f & 1 != 0,
                    connector: f & 4 != 0,
                    received: r.InOctets,
                    sent: r.OutOctets,
                    errors: r.InErrors + r.OutErrors,
                }
            })
            .collect();
        FreeMibTable(t as _);
        out
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Driver {
    pub instance_id: Option<String>,
    pub speed_setting: Option<String>,
    pub speed_choices: Vec<String>,
    pub speed_setting_auto: Option<bool>,
    pub max_bps: Option<u64>,
}

const NET_CLASS: &str = "{4D36E972-E325-11CE-BFC1-08002BE10318}";

/// Driver-side link settings of one adapter, straight from its registry entry.
pub fn driver(guid: &str, devices: &[super::pnp::Device]) -> Driver {
    let path = format!(r"SYSTEM\CurrentControlSet\Control\Network\{NET_CLASS}\{guid}\Connection");
    let mut d = Driver { instance_id: reg::string(Root::Machine, &path, "PnpInstanceID"), ..Default::default() };
    let Some(key) = d
        .instance_id
        .as_deref()
        .and_then(|id| devices.iter().find(|x| x.id.eq_ignore_ascii_case(id)))
        .and_then(|x| x.driver_key.clone())
    else {
        return d;
    };
    let base = format!(r"SYSTEM\CurrentControlSet\Control\Class\{key}");
    let choices: Vec<(String, String)> = Key::open(Root::Machine, &format!(r"{base}\Ndi\Params\*SpeedDuplex\Enum"))
        .map(|k| k.values().into_iter().filter_map(|(n, v)| Some((n, label(v.str()?)))).collect())
        .unwrap_or_default();
    d.max_bps = choices.iter().filter_map(|(_, l)| parse_speed(l)).max();
    if let Some(cur) = reg::string(Root::Machine, &base, "*SpeedDuplex") {
        d.speed_setting_auto = Some(cur == "0");
        d.speed_setting = choices.iter().find(|(n, _)| *n == cur).map(|(_, l)| l.clone());
    }
    d.speed_choices = choices.into_iter().map(|(_, l)| l).collect();
    d
}

/// "@oem5.inf,%x%;1.0 Gbps Full Duplex" -> "1.0 Gbps Full Duplex"
fn label(s: &str) -> String {
    if s.starts_with('@') { s.rsplit(';').next().unwrap_or(s) } else { s }.trim().to_string()
}

pub fn parse_speed(s: &str) -> Option<u64> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let num: String = s[start..].chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    let unit = s[start + num.len()..].trim_start().chars().next()?.to_ascii_uppercase();
    let v: f64 = num.replace(',', ".").trim_end_matches('.').parse().ok()?;
    let k = match unit {
        'G' => 1e9,
        'M' => 1e6,
        'K' => 1e3,
        _ => return None,
    };
    Some((v * k) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds() {
        assert_eq!(parse_speed("1.0 Gbps Full Duplex"), Some(1_000_000_000));
        assert_eq!(parse_speed("2.5 Gbps Full Duplex"), Some(2_500_000_000));
        assert_eq!(parse_speed("100 Mbps Half Duplex"), Some(100_000_000));
        assert_eq!(parse_speed("1000 Mbps"), Some(1_000_000_000));
        assert_eq!(parse_speed("Auto Negotiation"), None);
        assert_eq!(label("@oem5.inf,%x%;1.0 Gbps Full Duplex"), "1.0 Gbps Full Duplex");
    }
}
