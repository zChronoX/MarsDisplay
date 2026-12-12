//! Piccole funzioni condivise (prima duplicate in cinque file).

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::GetCurrentProcess;

/// Stringa UTF-16 terminata da zero per le API Win32.
pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Ora locale (sostituisce `chrono`).
pub fn local_time() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}

/// Memoria privata del processo in MB (lo stesso valore di "Memoria" in Gestione attività).
pub fn process_ram_mb() -> f32 {
    let mut pmc = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) }.is_ok();
    if ok {
        pmc.PagefileUsage as f32 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}
