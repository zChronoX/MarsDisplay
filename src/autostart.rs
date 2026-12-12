//! Avvio con Windows tramite `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//! Non servono più i privilegi di amministratore, quindi niente attività pianificata.

use crate::util::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SAM_FLAGS, REG_SZ,
};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "MarsDisplay";

struct Key(HKEY);

impl Key {
    fn open(access: REG_SAM_FLAGS) -> Result<Self, String> {
        let mut h = HKEY::default();
        let rc = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide(RUN_KEY).as_ptr()),
                0,
                access,
                &mut h,
            )
        };
        if rc == ERROR_SUCCESS {
            Ok(Self(h))
        } else {
            Err(format!("RegOpenKeyExW: {rc:?}"))
        }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

pub fn is_enabled() -> bool {
    let Ok(key) = Key::open(KEY_QUERY_VALUE) else {
        return false;
    };
    let mut size = 0u32;
    let rc = unsafe {
        RegQueryValueExW(
            key.0,
            PCWSTR(wide(VALUE_NAME).as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
    };
    rc == ERROR_SUCCESS && size > 0
}

pub fn set(enabled: bool) -> Result<(), String> {
    let key = Key::open(KEY_SET_VALUE)?;
    let name = wide(VALUE_NAME);
    let rc = if enabled {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
        let cmd = wide(&format!("\"{}\" --minimized", exe.display()));
        let bytes = unsafe { std::slice::from_raw_parts(cmd.as_ptr().cast::<u8>(), cmd.len() * 2) };
        unsafe { RegSetValueExW(key.0, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes)) }
    } else {
        match unsafe { RegDeleteValueW(key.0, PCWSTR(name.as_ptr())) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            rc => rc,
        }
    };
    if rc == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("registro: {rc:?}"))
    }
}
