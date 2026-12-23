//! `CORE.exe --markdown | --text | --json [--show-private] [--out file]`
use crate::export::Source;
use crate::live::Sampler;
use crate::prefs::Prefs;
use std::io::Write;
use std::time::{Duration, Instant};

pub const USAGE: &str = "\
CORE, a local and read-only rig viewer

  CORE.exe                 open the window
  CORE.exe --admin         open it with administrator rights (Windows asks first)
  CORE.exe --markdown      print every spec as Markdown
  CORE.exe --text          print a short summary
  CORE.exe --json          print everything as JSON

  --out FILE               write to a file instead of the screen
  --show-private           keep serial numbers, addresses and names
";

pub fn wants(args: &[String]) -> bool {
    args.iter().any(|a| matches!(a.as_str(), "--markdown" | "--text" | "--json" | "--help" | "-h" | "/?"))
}

/// Exit code for the shell.
pub fn run(args: &[String]) -> i32 {
    // A windowed program has no console of its own, so borrow the caller's
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(windows::Win32::System::Console::ATTACH_PARENT_PROCESS);
    }
    let has = |f: &str| args.iter().any(|a| a == f);
    if !has("--markdown") && !has("--text") && !has("--json") {
        print!("{USAGE}");
        return 0;
    }
    let mut live = Sampler::new();
    let started = Instant::now();
    let scan = crate::scan::run(None, &|_| {});
    std::thread::sleep(Duration::from_secs(1).saturating_sub(started.elapsed()));
    let live = live.sample();
    let prefs = Prefs::load();
    let s = Source { scan: &scan, live: Some(&live), dismissed: &prefs.dismissed, shield: !has("--show-private") };
    let c = if has("--json") { s.json() } else if has("--markdown") { s.markdown() } else { s.compact() };
    let r = match args.iter().position(|a| a == "--out").map(|i| args.get(i + 1)) {
        Some(Some(p)) => std::fs::write(p, &c.text).map(|_| eprintln!("Wrote {} fields to {p}", c.fields)),
        Some(None) => Err(std::io::Error::other("--out needs a file name")),
        None => std::io::stdout().write_all(c.text.as_bytes()),
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("CORE could not write the report: {e}");
            1
        }
    }
}
