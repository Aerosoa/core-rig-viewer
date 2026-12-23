//! Things CORE does only when asked: copy, save a report, restart with more rights.
use crate::util::wide;
use std::path::PathBuf;
use std::time::Duration;
use windows::core::{w, HRESULT, PCWSTR};
use windows::Win32::Foundation::{GetLastError, GlobalFree, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileSaveDialog, IFileSaveDialog, ShellExecuteExW, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SIGDN_FILESYSPATH};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId, IsIconic, MessageBoxW, PostMessageW, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, MB_ICONERROR, MB_OK, SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WM_CLOSE, WM_NULL};

pub const WINDOW_CLASS: &str = "CoreRigViewer";
const CF_UNICODETEXT: u32 = 13;

/// The clipboard must be open. It owns the memory from here on, unless this fails.
unsafe fn put(format: u32, data: &[u8]) -> windows::core::Result<()> {
    let mem = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
    let p = GlobalLock(mem) as *mut u8;
    if p.is_null() {
        let _ = GlobalFree(Some(mem));
        return Err(windows::core::Error::from_thread());
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
    let _ = GlobalUnlock(mem);
    SetClipboardData(format, Some(HANDLE(mem.0))).map(|_| ()).inspect_err(|_| {
        let _ = GlobalFree(Some(mem));
    })
}

/// Must run on the thread that owns `owner`.
pub fn copy_text(owner: HWND, text: &str) -> Result<(), String> {
    let data: Vec<u8> = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n")).iter().flat_map(|c| c.to_le_bytes()).collect();
    unsafe {
        // Another program may hold the clipboard for a moment
        let mut open = OpenClipboard(Some(owner));
        for _ in 0..12 {
            if open.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
            open = OpenClipboard(Some(owner));
        }
        open.map_err(|_| "Another program is using the clipboard. Try again in a moment.")?;
        // Windows can sync the clipboard to other devices. A copy of the rig stays on this one
        let r = EmptyClipboard().and_then(|_| put(CF_UNICODETEXT, &data)).and_then(|_| put(RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")), &[0; 4]));
        let _ = CloseClipboard();
        r.map_err(|e| format!("Windows refused the copy: {}", e.message()))
    }
}

/// Shows the normal Save window. `Ok(None)` means the person changed their mind.
/// Blocks, so call it from a thread of its own.
pub fn ask_save_path(owner: HWND, name: &str, kind: &str, ext: &str) -> Result<Option<PathBuf>, String> {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = (|| -> windows::core::Result<Option<PathBuf>> {
            let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            let (kind, spec, ext, name) = (wide(kind), wide(&format!("*.{ext}")), wide(ext), wide(name));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
            d.SetDefaultExtension(PCWSTR(ext.as_ptr()))?;
            d.SetFileName(PCWSTR(name.as_ptr()))?;
            d.SetTitle(w!("Export my rig"))?;
            d.SetOptions(d.GetOptions()? | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM)?;
            match d.Show(Some(owner)) {
                Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(None),
                r => r?,
            }
            let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(crate::util::from_wide_ptr(p.0));
            CoTaskMemFree(Some(p.0 as _));
            Ok(Some(path))
        })();
        if com.is_ok() {
            CoUninitialize();
        }
        r.map_err(|e| format!("The Save window did not open: {}", e.message()))
    }
}

/// Starts a second CORE through the Windows permission prompt. `Ok(false)` means "No" was chosen.
pub fn restart_elevated(owner: HWND) -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (exe, args) = (wide(&exe.to_string_lossy()), wide(&format!("--after {}", unsafe { GetCurrentProcessId() })));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        hwnd: owner,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    match unsafe { ShellExecuteExW(&mut i) } {
        Ok(()) => Ok(true),
        Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => Ok(false),
        Err(e) => Err(format!("Windows could not restart CORE: {}", e.message())),
    }
}

/// Lets the previous CORE finish closing before this one takes over.
pub fn wait_for_exit(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let h = super::Handle(h);
            let _ = WaitForSingleObject(h.0, 10_000) == WAIT_OBJECT_0;
        }
    }
}

/// True for the CORE that should open. A later one brings the first window forward instead.
/// The mutex lives as long as the process.
pub fn first_instance() -> bool {
    unsafe {
        let r = CreateMutexW(None, true, w!(r"Local\CORE.RigViewer"));
        // An elevated CORE owns the name when access is denied
        let taken = match &r {
            Ok(_) => GetLastError() == ERROR_ALREADY_EXISTS,
            Err(e) => e.code() == HRESULT::from_win32(ERROR_ACCESS_DENIED.0),
        };
        if !taken {
            return true;
        }
        // The other CORE holds the name for as long as it runs
        let ended_within = |ms: u32| match &r {
            Ok(name) => WaitForSingleObject(*name, ms) != WAIT_TIMEOUT,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(ms.into()));
                false
            }
        };
        // Started twice in quick succession, the other one may not have its window yet
        for _ in 0..30 {
            let Ok(w) = FindWindowW(PCWSTR(wide(WINDOW_CLASS).as_ptr()), None) else {
                if ended_within(50) {
                    return true;
                }
                continue;
            };
            // Started with more rights on purpose, so take over instead of handing back
            if super::is_admin() {
                let mut pid = 0;
                GetWindowThreadProcessId(w, Some(&mut pid));
                let _ = PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0));
                wait_for_exit(pid);
                return true;
            }
            // A window that no longer answers must not lock the person out
            if SendMessageTimeoutW(w, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 2000, None).0 == 0 {
                return true;
            }
            let _ = ShowWindow(w, if IsIconic(w).as_bool() { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(w);
            // One that was just closing does not come back. Then this one opens
            return ended_within(300);
        }
        true
    }
}

pub fn error_box(text: &str) {
    unsafe {
        MessageBoxW(None, PCWSTR(wide(text).as_ptr()), w!("CORE"), MB_OK | MB_ICONERROR);
    }
}

unsafe fn set<T>(h: HWND, a: DWMWINDOWATTRIBUTE, v: T) -> bool {
    DwmSetWindowAttribute(h, a, &v as *const T as _, std::mem::size_of::<T>() as u32).is_ok()
}

/// Rounded corners and the frosted backdrop of Windows 11. Returns whether the
/// backdrop is there, so the page can paint its own on older versions.
pub fn frost(h: HWND) -> bool {
    unsafe {
        set(h, DWMWA_WINDOW_CORNER_PREFERENCE, 2i32);
        set(h, DWMWA_SYSTEMBACKDROP_TYPE, 3i32)
    }
}

pub fn dark_frame(h: HWND, dark: bool) {
    unsafe { set(h, DWMWA_USE_IMMERSIVE_DARK_MODE, dark as i32) };
}

/// True while there is nothing on screen to update.
pub fn hidden(h: HWND) -> bool {
    unsafe { IsIconic(h).as_bool() || !windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(h).as_bool() }
}

