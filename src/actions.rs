//! The only things CORE can open: Windows' own settings pages and tools, by fixed id.
//! The interface sends an id, never a path or a command line.
use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Action {
    pub id: &'static str,
    /// Button text.
    pub label: &'static str,
    /// What the person will see, for the confirmation.
    pub opens: &'static str,
    /// What Windows is asked to open.
    pub target: &'static str,
    #[serde(skip)]
    args: &'static str,
}

const fn a(id: &'static str, label: &'static str, opens: &'static str, target: &'static str) -> Action {
    Action { id, label, opens, target, args: "" }
}

pub const ACTIONS: [Action; 38] = [
    a("display", "Open Display", "Settings > System > Display", "ms-settings:display"),
    a("display-advanced", "Open Advanced display", "Settings > System > Display > Advanced display", "ms-settings:display-advanced"),
    a("graphics", "Open Graphics", "Settings > System > Display > Graphics", "ms-settings:display-advancedgraphics"),
    a("game-mode", "Open Game Mode", "Settings > Gaming > Game Mode", "ms-settings:gaming-gamemode"),
    a("captures", "Open Captures", "Settings > Gaming > Captures", "ms-settings:gaming-gamedvr"),
    a("power", "Open Power", "Settings > System > Power", "ms-settings:powersleep"),
    a("update", "Open Windows Update", "Settings > Windows Update", "ms-settings:windowsupdate"),
    a("update-optional", "Open Optional updates", "Settings > Windows Update > Optional updates", "ms-settings:windowsupdate-optionalupdates"),
    a("storage", "Open Storage", "Settings > System > Storage", "ms-settings:storagesense"),
    a("startup", "Open Startup apps", "Settings > Apps > Startup", "ms-settings:startupapps"),
    a("apps", "Open Installed apps", "Settings > Apps > Installed apps", "ms-settings:appsfeatures"),
    a("ethernet", "Open Ethernet", "Settings > Network & internet > Ethernet", "ms-settings:network-ethernet"),
    a("wifi", "Open Wi-Fi", "Settings > Network & internet > Wi-Fi", "ms-settings:network-wifi"),
    a("network", "Open Network settings", "Settings > Network & internet", "ms-settings:network-status"),
    a("sound", "Open Sound", "Settings > System > Sound", "ms-settings:sound"),
    a("bluetooth", "Open Bluetooth", "Settings > Bluetooth & devices", "ms-settings:bluetooth"),
    a("about", "Open About", "Settings > System > About", "ms-settings:about"),
    a("recovery", "Open Recovery", "Settings > System > Recovery", "ms-settings:recovery"),
    a("location", "Open Location", "Settings > Privacy & security > Location", "ms-settings:privacy-location"),
    a("optional-features", "Open Optional features", "Settings > System > Optional features", "ms-settings:optionalfeatures"),
    a("security", "Open Windows Security", "Windows Security", "windowsdefender:"),
    a("device-security", "Open Device security", "Windows Security > Device security", "windowsdefender://devicesecurity"),
    a("firewall", "Open Firewall", "Windows Security > Firewall & network protection", "windowsdefender://network"),
    a("antivirus", "Open Virus protection", "Windows Security > Virus & threat protection", "windowsdefender://threat"),
    a("taskmgr", "Open Task Manager", "Task Manager", "taskmgr.exe"),
    a("resmon", "Open Resource Monitor", "Resource Monitor", "resmon.exe"),
    a("msinfo", "Open System Information", "System Information", "msinfo32.exe"),
    a("dxdiag", "Open DirectX Diagnostic", "DirectX Diagnostic Tool", "dxdiag.exe"),
    a("defrag", "Open Optimize Drives", "Optimize Drives", "dfrgui.exe"),
    a("cleanup", "Open Disk Cleanup", "Disk Cleanup", "cleanmgr.exe"),
    a("memtest", "Open Memory Diagnostic", "Windows Memory Diagnostic. It asks before it restarts anything", "mdsched.exe"),
    a("virtual-memory", "Open Performance Options", "Performance Options. Virtual memory is on the Advanced tab", "SystemPropertiesPerformance.exe"),
    Action { id: "devices", label: "Open Device Manager", opens: "Device Manager", target: "devmgmt.msc", args: "devmgmt.msc" },
    Action { id: "disks", label: "Open Disk Management", opens: "Disk Management", target: "diskmgmt.msc", args: "diskmgmt.msc" },
    Action { id: "tpm", label: "Open TPM Management", opens: "TPM Management. Windows may ask for permission first", target: "tpm.msc", args: "tpm.msc" },
    Action { id: "power-plans", label: "Open Power Options", opens: "Control Panel > Power Options", target: "powercfg.cpl", args: "powercfg.cpl" },
    Action { id: "adapters", label: "Open Network Connections", opens: "Control Panel > Network Connections", target: "ncpa.cpl", args: "ncpa.cpl" },
    a("nvidia-app", "Open NVIDIA App", "NVIDIA App, which checks for new drivers itself", "NVIDIA App.exe"),
];

const NVIDIA_APP: &str = r"NVIDIA Corporation\NVIDIA App\CEF\NVIDIA App.exe";

fn nvidia_app() -> Option<String> {
    let p = format!(r"{}\{NVIDIA_APP}", std::env::var("ProgramFiles").ok()?);
    std::path::Path::new(&p).exists().then_some(p)
}

pub fn find(id: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// Actions that exist on this PC.
pub fn available() -> Vec<Action> {
    ACTIONS.iter().filter(|a| a.id != "nvidia-app" || nvidia_app().is_some()).copied().collect()
}

/// (file, arguments) with every program pinned to its real folder.
fn command(a: &Action) -> Option<(String, String)> {
    let system = format!(r"{}\System32", std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    Some(match a.target {
        "NVIDIA App.exe" => (nvidia_app()?, String::new()),
        t if t.contains(':') => (t.to_string(), String::new()),
        t if t.ends_with(".msc") => (format!(r"{system}\mmc.exe"), format!(r"{system}\{}", a.args)),
        t if t.ends_with(".cpl") => (format!(r"{system}\control.exe"), a.args.to_string()),
        t => (format!(r"{system}\{t}"), a.args.to_string()),
    })
}

pub fn open(owner: HWND, id: &str) -> Result<&'static Action, String> {
    let a = find(id).ok_or("CORE does not know that tool.")?;
    let (file, args) = command(a).ok_or_else(|| format!("{} is not installed.", a.opens))?;
    let (file, args) = (crate::util::wide(&file), crate::util::wide(&args));
    let r = unsafe { ShellExecuteW(Some(owner), w!("open"), PCWSTR(file.as_ptr()), PCWSTR(args.as_ptr()), None, SW_SHOWNORMAL) };
    if r.0 as usize > 32 { Ok(a) } else { Err(format!("Windows could not open {}.", a.opens)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_programs_exist() {
        for (i, a) in ACTIONS.iter().enumerate() {
            assert!(ACTIONS[i + 1..].iter().all(|b| b.id != a.id), "{} twice", a.id);
            let Some((file, args)) = command(a) else { continue };
            if !a.target.contains(':') {
                assert!(std::path::Path::new(&file).exists(), "{file} is missing");
            }
            if a.target.ends_with(".msc") {
                assert!(std::path::Path::new(&args).exists(), "{args} is missing");
            }
        }
    }
}
