//! Running processes with CPU time and private memory, as Task Manager counts it.
use super::cpu::NtQuerySystemInformation;
use crate::facts::Process;
use crate::util::{u16_at, u32_at, u64_at, utf16z, wide};
use std::collections::HashMap;
use std::sync::Mutex;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

#[derive(Clone, Debug)]
pub struct Proc {
    pub name: String,
    pub cpu_100ns: u64,
    pub private_ws: u64,
}

pub fn list() -> HashMap<u32, Proc> {
    let mut size = 1usize << 20;
    for _ in 0..6 {
        let mut b = vec![0u64; size / 8]; // aligned
        let mut need = 0u32;
        let st = unsafe { NtQuerySystemInformation(5, b.as_mut_ptr() as _, size as u32, &mut need) } as u32;
        if st == 0xC0000004 {
            size = (need as usize + 65536).next_multiple_of(8);
            continue;
        }
        if st != 0 {
            break;
        }
        let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr() as *const u8, size) };
        return parse(bytes, b.as_ptr() as u64).unwrap_or_default();
    }
    HashMap::new()
}

fn parse(d: &[u8], base: u64) -> Option<HashMap<u32, Proc>> {
    let (mut i, mut out) = (0usize, HashMap::new());
    loop {
        let next = u32_at(d, i)? as usize;
        let len = u16_at(d, i + 56)? as usize;
        let ptr = u64_at(d, i + 64)?;
        let pid = u64_at(d, i + 80)? as u32;
        let name = match ptr.checked_sub(base) {
            Some(o) if len > 0 => {
                let s = d.get(o as usize..o as usize + len)?;
                String::from_utf16_lossy(&s.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
            }
            _ => String::new(),
        };
        out.insert(pid, Proc { name, cpu_100ns: u64_at(d, i + 40)? + u64_at(d, i + 48)?, private_ws: u64_at(d, i + 8)? });
        if next == 0 {
            return Some(out);
        }
        i += next;
    }
}

/// Adds up all processes of the same program between two samples.
/// `span` is the elapsed time in 100 ns units.
pub fn groups(a: &HashMap<u32, Proc>, b: &HashMap<u32, Proc>, span: u64, threads: u32) -> Vec<Process> {
    let whole = (span.max(1) * threads.max(1) as u64) as f64;
    let mut out: HashMap<&str, (u32, Process)> = HashMap::new();
    for (pid, p) in b.iter().filter(|(pid, _)| **pid != 0) {
        // A process that started in between has no baseline, so its total is its delta
        let used = p.cpu_100ns.saturating_sub(a.get(pid).filter(|o| o.name == p.name).map_or(0, |o| o.cpu_100ns));
        let g = out.entry(&p.name).or_insert_with(|| (*pid, Process { exe: p.name.clone(), ..Default::default() }));
        g.1.count += 1;
        g.1.cpu += used as f64 / whole * 100.0;
        g.1.ram += p.private_ws;
    }
    out.into_values().map(|(pid, mut g)| {
        g.name = pid.to_string(); // resolved by `named` for the few that are shown
        g.cpu = (g.cpu * 10.0).round() / 10.0;
        g
    }).collect()
}

/// The `n` heaviest by processor and by memory, with readable names.
pub fn top(mut l: Vec<Process>, n: usize) -> Vec<Process> {
    l.sort_by(|a, b| b.ram.cmp(&a.ram));
    let mut keep: Vec<Process> = l.iter().take(n).cloned().collect();
    l.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.ram.cmp(&a.ram)));
    for p in l.into_iter().take(n) {
        if !keep.iter().any(|k| k.exe == p.exe) {
            keep.push(p);
        }
    }
    for p in &mut keep {
        p.name = friendly(p.name.parse().unwrap_or(0), &p.exe);
    }
    keep
}

/// "chrome.exe" -> "Google Chrome", from the program's own version info.
pub fn friendly(pid: u32, exe: &str) -> String {
    static CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let mut lock = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = lock.get_or_insert_with(HashMap::new);
    if let Some(n) = cache.get(exe) {
        return n.clone();
    }
    let known = match exe {
        "System" => Some("Windows kernel and drivers"),
        "Memory Compression" => Some("Compressed memory"),
        "Registry" => Some("Windows Registry"),
        "svchost.exe" => Some("Windows services"),
        "MsMpEng.exe" => Some("Microsoft Defender Antivirus"),
        "dwm.exe" => Some("Desktop Window Manager"),
        "WmiPrvSE.exe" => Some("WMI Provider Host"),
        "csrss.exe" => Some("Client Server Runtime Process"),
        "lsass.exe" => Some("Local Security Authority"),
        "services.exe" => Some("Service Control Manager"),
        "audiodg.exe" => Some("Windows Audio Device Graph"),
        "fontdrvhost.exe" => Some("Font Driver Host"),
        "vmmemWSL" | "vmmem" => Some("Virtual machine memory (WSL)"),
        "MpDefenderCoreService.exe" | "NisSrv.exe" => Some("Microsoft Defender services"),
        _ => None,
    };
    let n = known.map(str::to_string).or_else(|| describe(&image_path(pid)?)).unwrap_or_else(|| {
        exe.strip_suffix(".exe").unwrap_or(exe).to_string()
    });
    cache.insert(exe.to_string(), n.clone());
    n
}

fn image_path(pid: u32) -> Option<String> {
    unsafe {
        let h = super::Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// The program's own description from its version info.
pub fn describe(path: &str) -> Option<String> {
    let p = wide(path);
    unsafe {
        let n = GetFileVersionInfoSizeW(PCWSTR(p.as_ptr()), None);
        if n == 0 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(PCWSTR(p.as_ptr()), None, n, b.as_mut_ptr() as _).ok()?;
        let q = |key: &str| -> Option<&[u16]> {
            let (mut v, mut len) = (std::ptr::null_mut(), 0u32);
            VerQueryValueW(b.as_ptr() as _, PCWSTR(wide(key).as_ptr()), &mut v, &mut len)
                .as_bool()
                .then(|| std::slice::from_raw_parts(v as *const u16, len as usize))
        };
        let t = q("\\VarFileInfo\\Translation").filter(|t| t.len() >= 2)?;
        let desc = q(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1])).map(utf16z)?;
        let desc = desc.trim().to_string();
        (!desc.is_empty() && desc.len() < 60).then_some(desc)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn groups_by_program() {
        let p = |n: &str, c, r| super::Proc { name: n.into(), cpu_100ns: c, private_ws: r };
        let a = [(1, p("a.exe", 100, 5)), (2, p("a.exe", 0, 5)), (3, p("b.exe", 50, 1))].into();
        let b = [(1, p("a.exe", 600, 5)), (2, p("a.exe", 500, 7)), (3, p("c.exe", 40, 1))].into();
        let mut g = super::groups(&a, &b, 1000, 2);
        g.sort_by(|x, y| x.exe.cmp(&y.exe));
        assert_eq!((g[0].count, g[0].cpu, g[0].ram), (2, 50.0, 12));
        assert_eq!((g[1].exe.as_str(), g[1].cpu), ("c.exe", 2.0)); // reused pid is a new program
    }

    #[test]
    fn finds_itself() {
        let l = super::list();
        let me = l.get(&std::process::id()).expect("own process listed");
        assert!(me.private_ws > 0 && !me.name.is_empty());
    }
}
