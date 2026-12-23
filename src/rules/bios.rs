//! Where each motherboard brand keeps a setting, so guides match the screen people see.
use super::{step, Step};
use crate::facts::{Board, Cpu, Facts};

pub struct Bios {
    pub brand: String,
    pub board: String,
    /// Brand and model together, for "your ...".
    pub name: String,
    known: bool,
    /// From Dell, HP and the like. They offer BIOS updates as a program for Windows.
    pub ready_made: bool,
    pub key: &'static str,
    pub advanced: &'static str,
    pub flash: &'static str,
    pub site: &'static str,
    pub profile: &'static str,
    pub memory: &'static str,
    pub rebar: &'static str,
    pub virtualization: &'static str,
    pub secure_boot: &'static str,
    pub tpm: &'static str,
    pub csm: &'static str,
}

pub fn of(f: &Facts) -> Bios {
    let empty = Board::default();
    let b = f.board.as_ref().unwrap_or(&empty);
    let amd = f.cpu.as_ref().is_some_and(|c: &Cpu| c.vendor == "AMD");
    let ddr5 = f.memory.as_ref().and_then(|m| m.ddr.as_deref()).is_some_and(|d| d.contains('5'));
    let brand = b.vendor.clone().unwrap_or_else(|| "Your motherboard maker".into());
    let profile = match (amd, ddr5, brand.as_str()) {
        (true, true, _) => "EXPO",
        (true, false, "ASUS") => "D.O.C.P.",
        _ => "XMP",
    };
    let ready_made = matches!(brand.as_str(), "Dell" | "HP" | "Lenovo" | "Acer");
    // On a ready-made PC, the name of the board means nothing to the maker's website, but the model does
    let model = f.overview.as_ref().filter(|_| ready_made).and_then(|o| o.model.clone()).or_else(|| b.product.clone());
    let pick = |intel: &'static str, amd_text: &'static str| if amd { amd_text } else { intel };
    let mut o = Bios {
        board: model.clone().unwrap_or_else(|| "your motherboard".into()),
        name: match (&b.vendor, &model) {
            (Some(v), Some(p)) if !p.starts_with(v.as_str()) => format!("{v} {p}"),
            (_, Some(p)) => p.clone(),
            (Some(v), None) => format!("{v} motherboard"),
            _ => "motherboard".into(),
        },
        known: b.vendor.is_some(),
        ready_made,
        profile,
        key: "Del or F2",
        advanced: "switch to the advanced view if the BIOS opens in a simple one",
        flash: "the update tool in the Tools or Advanced menu",
        site: "your motherboard maker's support website",
        memory: "the memory or overclocking menu, then the memory profile setting",
        rebar: "Advanced or PCI settings: turn on Above 4G Decoding, then Resizable BAR",
        virtualization: pick("the CPU menu: turn on Intel Virtualization Technology (VT-x)", "the CPU menu: turn on SVM Mode"),
        secure_boot: "the Boot or Security menu, then Secure Boot",
        tpm: pick("the Security or Advanced menu: turn on Intel PTT", "the Security or Advanced menu: turn on AMD fTPM"),
        csm: "the Boot menu: turn off CSM (Compatibility Support Module)",
        brand,
    };
    match o.brand.as_str() {
        "ASUS" => {
            o.advanced = "press F7 for Advanced Mode";
            o.flash = "Tool > ASUS EZ Flash 3 Utility";
            o.site = "asus.com/support";
            o.memory = "Ai Tweaker > Ai Overclock Tuner";
            o.rebar = "Advanced > PCI Subsystem Settings: set Above 4G Decoding to Enabled, then Re-Size BAR Support to Enabled";
            o.virtualization = pick("Advanced > CPU Configuration: set Intel (VMX) Virtualization Technology to Enabled", "Advanced > CPU Configuration: set SVM Mode to Enabled");
            o.secure_boot = "Boot > Secure Boot: set OS Type to Windows UEFI mode";
            o.tpm = pick("Advanced > PCH-FW Configuration: set PTT to Enable", "Advanced > AMD fTPM configuration: choose Firmware TPM");
            o.csm = "Boot > CSM (Compatibility Support Module): set Launch CSM to Disabled";
        }
        "MSI" => {
            o.key = "Del";
            o.advanced = "press F7 for Advanced Mode";
            o.flash = "M-FLASH";
            o.site = "msi.com/support";
            o.memory = "the XMP or EXPO button at the top of the screen, or OC > Extreme Memory Profile";
            o.rebar = "Settings > Advanced > PCI Subsystem Settings: turn on Above 4G memory, then Re-Size BAR Support";
            o.virtualization = pick("OC > CPU Features: set Intel Virtualization Tech to Enabled", "OC > CPU Features: set SVM Mode to Enabled");
            o.secure_boot = "Settings > Security > Secure Boot";
            o.tpm = "Settings > Security > Trusted Computing: turn on Security Device Support";
            o.csm = "Settings > Advanced > Windows OS Configuration: set BIOS CSM/UEFI Mode to UEFI";
        }
        "Gigabyte" => {
            o.key = "Del";
            o.advanced = "press F2 for Advanced Mode";
            o.flash = "Q-Flash (F8)";
            o.site = "gigabyte.com/support";
            o.memory = "Tweaker > Extreme Memory Profile (X.M.P.)";
            o.rebar = "Settings > IO Ports: turn on Above 4G Decoding, then Re-Size BAR Support";
            o.virtualization = pick("Tweaker > Advanced CPU Settings: turn on VT-x", "Tweaker > Advanced CPU Settings: turn on SVM Mode");
            o.secure_boot = "Boot > Secure Boot";
            o.tpm = pick("Settings > Miscellaneous: turn on Intel Platform Trust Technology (PTT)", "Settings > Miscellaneous: turn on AMD CPU fTPM");
            o.csm = "Boot > CSM Support: set it to Disabled";
        }
        "ASRock" => {
            o.key = "F2 or Del";
            o.advanced = "press F6 for Advanced Mode";
            o.flash = "Tool > Instant Flash";
            o.site = "asrock.com/support";
            o.memory = "OC Tweaker > DRAM Configuration > Load XMP Setting";
            o.rebar = "Advanced > Chipset Configuration: turn on Above 4G Decoding, then Re-Size BAR Support";
            o.virtualization = pick("Advanced > CPU Configuration: turn on Intel Virtualization Technology", "Advanced > CPU Configuration: turn on SVM Mode");
            o.secure_boot = "Security > Secure Boot";
            o.tpm = pick("Security: turn on Intel Platform Trust Technology", "Advanced > CPU Configuration: turn on AMD fTPM switch");
            o.csm = "Boot > CSM: set it to Disabled";
        }
        // Their menus differ from model to model, but not the key and the website
        "Dell" => (o.key, o.site) = ("F2", "dell.com/support"),
        "HP" => (o.key, o.site) = ("F10", "support.hp.com"),
        "Lenovo" => (o.key, o.site) = ("F1 or F2", "support.lenovo.com"),
        "Acer" => (o.key, o.site) = ("F2 or Del", "acer.com/support"),
        _ => {}
    }
    o
}

impl Bios {
    /// The first step of every BIOS guide.
    pub fn enter(&self) -> Step {
        Step {
            title: "Open the BIOS".into(),
            body: format!(
                "Save your work and restart. As soon as {} appears, tap {} repeatedly. Then {}. If Windows starts too fast to catch it, use Settings > System > Recovery > Advanced startup > Restart now, then Troubleshoot > Advanced options > UEFI Firmware Settings.",
                if self.known { format!("the {} logo", self.brand) } else { "the first logo".into() },
                self.key,
                self.advanced
            ),
            action: Some("recovery"),
        }
    }
    /// From the downloaded file to the updated BIOS.
    pub fn install(&self, f: &Facts) -> Vec<Step> {
        let (drives, volumes) = f.storage.as_ref().map_or((&[][..], &[][..]), |s| (&s.drives[..], &s.volumes[..]));
        let mut steps = vec![];
        if volumes.iter().any(|v| v.encryption.as_deref() == Some("BitLocker on")) {
            steps.push(step("Suspend BitLocker", "Search the Start menu for Manage BitLocker and choose Suspend protection. Otherwise Windows asks for the recovery key after the update."));
        }
        if self.ready_made {
            steps.push(step("Run the download", "Close your programs, and on a laptop plug in the charger. Then start the file. It restarts the PC and updates the BIOS by itself. Leave it alone until Windows is back."));
            return steps;
        }
        // A stick that is already FAT32 is exactly what the update tool wants
        let stick = volumes.iter().find(|v| v.removable && v.fs.as_deref() == Some("FAT32")).map(|v| {
            let name = drives.iter().find(|d| Some(d.index) == v.drive).map_or("USB stick", |d| d.model.as_str());
            format!(" Your {name} ({}) is already FAT32, so it will work.", v.letter)
        });
        steps.push(step("Put it on a USB stick", format!("Unzip the download and copy the BIOS file to a USB stick formatted as FAT32.{}", stick.unwrap_or_default())));
        steps.push(self.enter());
        steps.push(step("Update", format!("Open {}, choose the file on the stick, and confirm. It takes a few minutes and restarts by itself.", self.flash)));
        steps
    }
    pub fn save(&self, then: &str) -> Step {
        Step { title: "Save and check".into(), body: format!("Press F10 and confirm to save and restart.{}{then} Then open CORE and press Re-scan.", if then.is_empty() { "" } else { " " }), action: None }
    }
}
