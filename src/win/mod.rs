//! Native Windows reads. Everything in here only queries; nothing writes to the
//! registry, firmware, drivers or devices.
pub mod audio;
pub mod battery;
pub mod bluetooth;
pub mod cpu;
pub mod disk;
pub mod display;
pub mod gfx;
pub mod input;
pub mod net;
pub mod nvml;
pub mod pdh;
pub mod pnp;
pub mod power;
pub mod proc;
pub mod reg;
pub mod shell;
pub mod smbios;
pub mod tpm;
pub mod usb;
pub mod wlan;
pub mod wmi;

use crate::util::wide;
use std::sync::OnceLock;
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, HMODULE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::IO::DeviceIoControl;

pub fn is_admin() -> bool {
    static A: OnceLock<bool> = OnceLock::new();
    *A.get_or_init(|| unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() })
}

/// Keeps a multithreaded COM apartment alive for all worker threads.
pub fn init_com() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| unsafe {
        let _ = windows::Win32::System::Com::CoIncrementMTAUsage();
    });
}

/// An optional system library. Only System32 is searched, so a planted DLL next
/// to the exe can never be picked up. Never unloaded: callers keep pointers.
#[derive(Clone, Copy)]
pub struct Lib(HMODULE);
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

impl Lib {
    pub fn load(dll: &str) -> Option<Lib> {
        unsafe { LoadLibraryExW(PCWSTR(wide(dll).as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok().map(Lib) }
    }

    /// Looks up an export.
    ///
    /// # Safety
    /// `F` must be the correct `extern "system"` function pointer type for `name`.
    pub unsafe fn get<F: Copy>(&self, name: &str) -> Option<F> {
        assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<usize>());
        let n = std::ffi::CString::new(name).ok()?;
        GetProcAddress(self.0, PCSTR(n.as_ptr() as _)).map(|p| std::mem::transmute_copy(&p))
    }
}

/// One export from one library.
///
/// # Safety
/// Same contract as [`Lib::get`].
pub(crate) unsafe fn dynamic<F: Copy>(dll: &str, name: &str) -> Option<F> {
    Lib::load(dll)?.get(name)
}

/// Closes the handle on drop.
pub struct Handle(pub HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Access {
    /// Metadata and query IOCTLs only. Works without elevation.
    Query,
    /// Some drivers insist on a read/write handle even for query IOCTLs.
    ReadWrite,
}

pub fn open_device(path: &str, access: Access) -> Option<Handle> {
    let rights = match access {
        Access::Query => 0,
        Access::ReadWrite => GENERIC_READ.0 | GENERIC_WRITE.0,
    };
    unsafe {
        CreateFileW(
            PCWSTR(wide(path).as_ptr()),
            rights,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()
        .map(Handle)
    }
}

/// Sends a query IOCTL and returns the bytes the driver produced.
pub fn ioctl(h: &Handle, code: u32, input: &[u8], out_len: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; out_len];
    let mut got = 0u32;
    unsafe {
        DeviceIoControl(
            h.0,
            code,
            (!input.is_empty()).then_some(input.as_ptr() as _),
            input.len() as u32,
            Some(out.as_mut_ptr() as _),
            out_len as u32,
            Some(&mut got),
            None,
        )
        .ok()?;
    }
    out.truncate(got as usize);
    Some(out)
}
