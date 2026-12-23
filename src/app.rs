//! The window. Everything the page loads comes out of this exe: there is no web
//! server, no open port, and the engine is told to resolve no names at all.
use crate::bridge::{Core, Msg};
use crate::prefs::{self, Prefs};
use crate::win::{is_admin, shell};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Icon, Theme, Window, WindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED};
use webview2_com::ProcessFailedEventHandler;
use windows::Win32::Foundation::HWND;
use wry::http::{header, Request, Response};
use wry::{NewWindowResponse, PermissionResponse, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

const ORIGIN: &str = "http://core.localhost";
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'none'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'";
/// Keeps the engine itself quiet: no updates, no checks, no usage reports, no sign-in and no name lookups,
/// not even for the page's own address, because CORE answers that one before the engine looks for it.
/// These flags only reach its web traffic. What stops its account library is `engine_folder`.
const ENGINE: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,OptimizationHints,Translate,MediaRouter,AutofillServerCommunication,DnsOverHttpsUpgrade,AsyncDns,msImplicitSignin,msEdgeOSAccountInfoSubstrate \
    --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --disable-breakpad --no-pings --no-first-run \
    --metrics-recording-only --allow-browser-signin=false \
    --dns-prefetch-disable --host-resolver-rules=\"MAP * ~NOTFOUND\"";
/// Opens without taking the keyboard away from whatever is in use, for test runs.
fn quiet() -> bool {
    cfg!(debug_assertions) && std::env::var_os("CORE_BACKGROUND").is_some()
}
const SIZE: (f64, f64) = (1280.0, 820.0);
const SMALLEST: (f64, f64) = (860.0, 560.0);
/// What the event loop returns when the engine has ended.
const LOST: i32 = 3;

macro_rules! ui { ($($path:literal => $mime:literal),* $(,)?) => {
    const FILES: &[(&str, &str, &[u8])] = &[$(($path, $mime, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/ui/dist/", $path)))),*];
} }
ui! {
    "index.html" => "text/html; charset=utf-8",
    "app.js" => "text/javascript; charset=utf-8",
    "app.css" => "text/css; charset=utf-8",
    "inter.woff2" => "font/woff2",
}

fn serve(path: &str) -> Response<Cow<'static, [u8]>> {
    let name = match path.trim_start_matches('/') {
        "" => "index.html",
        p => p,
    };
    let found = FILES.iter().find(|f| f.0 == name);
    let body = match found {
        // Lets a developer reload the interface without rebuilding the exe
        #[cfg(debug_assertions)]
        Some(f) if std::env::var_os("CORE_UI").is_some() => {
            let p = std::path::Path::new(&std::env::var_os("CORE_UI").unwrap_or_default()).join(name);
            std::fs::read(p).map(Cow::Owned).unwrap_or(Cow::Borrowed(f.2))
        }
        Some(f) => Cow::Borrowed(f.2),
        None => Cow::Borrowed(&b"Not found"[..]),
    };
    Response::builder()
        .status(if found.is_some() { 200 } else { 404 })
        .header(header::CONTENT_TYPE, found.map_or("text/plain", |f| f.1))
        .header(header::CONTENT_SECURITY_POLICY, CSP)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .body(body)
        .unwrap_or_default()
}

pub fn run() -> i32 {
    unsafe {
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(windows::core::w!("CORE.RigViewer"));
    }
    if !shell::first_instance() {
        return 0;
    }
    match open() {
        Ok(LOST) => {
            shell::error_box("Something ended the part of Windows that draws CORE's window, so CORE has to close.\n\nNothing on your PC was changed. Start CORE again to go on.");
            1
        }
        Ok(code) => code,
        Err(e) => {
            shell::error_box(&format!(
                "CORE could not open its window.\n\n{e}\n\nCORE draws its window with Microsoft Edge WebView2, which is part of Windows 11. If it was removed, install \"WebView2 Runtime\" from Microsoft and start CORE again."
            ));
            1
        }
    }
}

fn open() -> Result<i32, Box<dyn std::error::Error>> {
    let mut events = EventLoopBuilder::<Msg>::with_user_event().build();
    let prefs = Prefs::load();
    let icon = Icon::from_resource(1, None).ok();
    let mut b = WindowBuilder::new()
        .with_title("CORE")
        .with_window_classname(shell::WINDOW_CLASS)
        .with_window_icon(icon.clone())
        .with_taskbar_icon(icon)
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_transparent(true)
        .with_visible(false)
        .with_focused(!quiet())
        .with_min_inner_size(LogicalSize::new(SMALLEST.0, SMALLEST.1))
        .with_inner_size(LogicalSize::new(SIZE.0, SIZE.1));
    let screens: Vec<_> = events.available_monitors().map(|m| (m.position().to_logical::<f64>(m.scale_factor()), m.size().to_logical::<f64>(m.scale_factor()))).collect();
    if let Some([x, y, w, h]) = prefs.window.filter(|r| visible(*r, &screens)) {
        b = b.with_inner_size(LogicalSize::new(w.max(SMALLEST.0), h.max(SMALLEST.1))).with_position(LogicalPosition::new(x, y));
    } else if let Some(m) = events.primary_monitor() {
        // Centered, and never larger than the screen
        let (s, p) = (m.size().to_logical::<f64>(m.scale_factor()), m.position().to_logical::<f64>(m.scale_factor()));
        let (w, h) = (SIZE.0.min(s.width * 0.94), SIZE.1.min((s.height - 48.0) * 0.96));
        b = b.with_inner_size(LogicalSize::new(w, h)).with_position(LogicalPosition::new(p.x + (s.width - w) / 2.0, p.y + (s.height - 48.0 - h) / 2.0));
    }
    let window = b.with_maximized(prefs.maximized).build(&events)?;
    let hwnd = HWND(window.hwnd() as _);
    let frosted = shell::frost(hwnd);
    shell::dark_frame(hwnd, match prefs.theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => window.theme() == Theme::Dark,
    });

    let proxy = events.create_proxy();
    let first = serde_json::to_string(&serde_json::json!({ "theme": prefs.theme, "frosted": frosted }))?;
    let core = Core::new(window.hwnd(), frosted, prefs, Box::new(move |m| {
        let _ = proxy.send_event(m);
    }));

    // An elevated engine cannot share its folder with a normal one
    let mut context = WebContext::new(Some(engine_folder(prefs::folder().join(if is_admin() { "WebView-admin" } else { "WebView" }))));
    let ipc = core.clone();
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("core".into(), |_, r: Request<Vec<u8>>| serve(r.uri().path()))
        .with_url("core://localhost/")
        .with_initialization_script(format!("window.__first={first}"))
        .with_transparent(true)
        .with_ipc_handler(move |r: Request<String>| {
            if r.uri().to_string().starts_with(ORIGIN) {
                ipc.handle(r.body());
            }
        })
        .with_navigation_handler(|u| u.starts_with(ORIGIN) || u.starts_with("core://localhost"))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_permission_handler(|_| PermissionResponse::Deny)
        .with_general_autofill_enabled(false)
        .with_hotkeys_zoom(false)
        .with_devtools(cfg!(debug_assertions))
        .with_browser_accelerator_keys(cfg!(debug_assertions))
        .with_default_context_menus(cfg!(debug_assertions))
        .with_additional_browser_args(ENGINE)
        .build(&window)?;

    watch_engine(&view, events.create_proxy())?;
    // An empty window is still better than none, and a page that never reports in gets a second chance
    let (late, page) = (events.create_proxy(), core.clone());
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let _ = late.send_event(Msg::Show);
        std::thread::sleep(Duration::from_secs(4));
        if !page.heard.load(SeqCst) {
            let _ = late.send_event(Msg::Reload);
        }
    });
    let mut reloads = 0;

    let shown = OnceLock::new();
    let mut maximized = window.is_maximized();
    let tell = |max: bool| {
        let _ = view.evaluate_script(&format!("window.__core?.event({{type:'window',maximized:{max}}})"));
    };
    let code = events.run_return(|event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } | Event::UserEvent(Msg::Quit) => {
                remember(&window, &core);
                window.set_visible(false);
                *flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } if window.is_maximized() != maximized => {
                maximized = !maximized;
                tell(maximized);
            }
            Event::UserEvent(m) => match m {
                Msg::Eval(js) => {
                    let _ = view.evaluate_script(&js);
                }
                Msg::Clipboard(id, text, answer) => core.reply(id, shell::copy_text(hwnd, &text).map(|_| answer)),
                Msg::Dark(on) => shell::dark_frame(hwnd, on),
                Msg::Zoom(f) => {
                    let _ = view.zoom(f);
                }
                Msg::Show => {
                    shown.get_or_init(|| {
                        window.set_visible(true);
                        if !quiet() {
                            window.set_focus();
                            let _ = view.focus();
                        }
                        tell(maximized);
                    });
                }
                Msg::Window(op) => match op.as_str() {
                    "minimize" => window.set_minimized(true),
                    "maximize" => window.set_maximized(!window.is_maximized()),
                    "close" => {
                        remember(&window, &core);
                        window.set_visible(false);
                        *flow = ControlFlow::Exit;
                    }
                    _ => {}
                },
                Msg::Reload if reloads < 5 => {
                    reloads += 1;
                    let _ = view.load_url(ORIGIN);
                }
                Msg::Reload | Msg::Lost => {
                    remember(&window, &core);
                    window.set_visible(false);
                    *flow = ControlFlow::ExitWithCode(LOST);
                }
                Msg::Quit => {}
            },
            _ => {}
        }
    });
    Ok(code)
}

/// The window's own buttons are part of the page. So when the process of the page ends, for example
/// because memory ran out, the page has to come back.
fn watch_engine(view: &WebView, proxy: EventLoopProxy<Msg>) -> windows::core::Result<()> {
    let failed = ProcessFailedEventHandler::create(Box::new(move |_, args| {
        let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND(-1);
        if let Some(a) = args {
            unsafe { a.ProcessFailedKind(&mut kind)? };
        }
        // The engine replaces its other processes by itself
        let _ = match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => proxy.send_event(Msg::Reload),
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => proxy.send_event(Msg::Lost),
            _ => Ok(()),
        };
        Ok(())
    }));
    unsafe { view.webview().add_ProcessFailed(&failed, &mut 0) }
}

/// A new, empty folder for the engine at every start. When it finds a profile that was used before, it
/// signs in with the Windows account and fetches its details and picture from Microsoft, whatever the
/// flags say. CORE keeps nothing in there, so nothing is lost.
fn engine_folder(base: PathBuf) -> PathBuf {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64);
    // The process number keeps two copies apart that start in the same instant
    let new = base.join(format!("{now}-{}", std::process::id()));
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3)); // the window comes first
        clear(&base, now);
    });
    new
}

/// Deletes the folders of earlier starts. Those of the last minute stay: one is from this start, and
/// another could belong to a copy that is just opening.
fn clear(base: &Path, now: u64) {
    for old in std::fs::read_dir(base).into_iter().flatten().flatten().map(|e| e.path()) {
        let made: u64 = old.file_stem().and_then(|n| n.to_str()?.split('-').next()?.parse().ok()).unwrap_or(0);
        if made.abs_diff(now) < 60_000 {
            continue;
        }
        // Renaming fails while an engine still uses the folder. That one goes at a later start
        let gone = old.with_extension("old");
        if std::fs::rename(&old, &gone).is_ok() {
            let _ = std::fs::remove_dir_all(gone);
        }
    }
}

/// At least a grabbable part of the title bar must be on some screen.
fn visible([x, y, w, h]: [f64; 4], screens: &[(LogicalPosition<f64>, LogicalSize<f64>)]) -> bool {
    let ok = [x, y, w, h].iter().all(|v| v.is_finite()) && w > 200.0 && h > 200.0;
    ok && screens.iter().any(|(p, s)| x + w > p.x + 120.0 && x < p.x + s.width - 120.0 && y >= p.y - 10.0 && y < p.y + s.height - 80.0)
}

fn remember(w: &Window, core: &Core) {
    let mut p = core.prefs.lock().unwrap_or_else(|e| e.into_inner());
    p.maximized = w.is_maximized();
    if !p.maximized && !w.is_minimized() {
        if let Ok(at) = w.outer_position() {
            let (at, size) = (at.to_logical::<f64>(w.scale_factor()), w.inner_size().to_logical::<f64>(w.scale_factor()));
            p.window = Some([at.x, at.y, size.width, size.height].map(f64::round));
        }
    }
    p.save();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_on_a_missing_screen_is_not_restored() {
        let screens = [(LogicalPosition::new(0.0, 0.0), LogicalSize::new(1920.0, 1080.0))];
        assert!(visible([100.0, 100.0, 1200.0, 800.0], &screens));
        assert!(visible([-600.0, 0.0, 1200.0, 800.0], &screens));
        assert!(!visible([2500.0, 100.0, 1200.0, 800.0], &screens));
        assert!(!visible([100.0, 1060.0, 1200.0, 800.0], &screens));
        assert!(!visible([f64::NAN, 0.0, 1200.0, 800.0], &screens));
    }

    #[test]
    fn old_engine_folders_go_and_used_ones_stay() {
        let base = std::env::temp_dir().join(format!("core-test-{}", std::process::id()));
        for d in ["1-7", "2-7", "3-7.old", "EBWebView", "940001-8", "1000000-9"] {
            std::fs::create_dir_all(base.join(d).join("EBWebView")).unwrap();
            std::fs::write(base.join(d).join("EBWebView").join("Local State"), "{}").unwrap();
        }
        let used = std::fs::File::open(base.join("2-7").join("EBWebView").join("Local State")).unwrap();
        clear(&base, 1_000_000);
        let mut left: Vec<_> = std::fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["1000000-9", "2-7", "940001-8"]);
        assert!(base.join("2-7").join("EBWebView").join("Local State").exists());
        drop(used);
        clear(&base, 1_000_000);
        assert!(!base.join("2-7").exists());
        let new = engine_folder(base.clone());
        assert!(!new.exists() && new.to_string_lossy().ends_with(&format!("-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn serves_only_its_own_files() {
        assert_eq!(serve("/").headers()[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert_eq!(serve("/app.js").status(), 200);
        assert_eq!(serve("/../Cargo.toml").status(), 404);
        assert!(serve("/").headers().contains_key(header::CONTENT_SECURITY_POLICY));
    }
}
