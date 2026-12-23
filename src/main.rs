#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The graphics API probe runs in a child process, so a bad driver cannot take CORE down
    if args.iter().any(|a| a == "--probe-gpu") {
        println!("{}", serde_json::to_string(&rig::win::gfx::run_probe()).unwrap_or_default());
        return;
    }
    if rig::headless::wants(&args) {
        std::process::exit(rig::headless::run(&args));
    }
    // For start-admin.bat: Windows asks, then a new CORE opens with more rights
    if args.iter().any(|a| a == "--admin") && !rig::win::is_admin() {
        if let Err(e) = rig::win::shell::restart_elevated(Default::default()) {
            rig::win::shell::error_box(&e);
        }
        return;
    }
    if let Some(pid) = args.iter().position(|a| a == "--after").and_then(|i| args.get(i + 1)?.parse().ok()) {
        rig::win::shell::wait_for_exit(pid);
    }
    std::process::exit(rig::app::run());
}
