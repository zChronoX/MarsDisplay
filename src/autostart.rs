use crate::telemetry::pawnio::is_process_elevated;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "MarsDisplay";
const TASK_PATH: &str = r"C:\Windows\System32\Tasks\MarsDisplay";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn is_autostart_enabled() -> bool {
    if Path::new(TASK_PATH).exists() {
        return true;
    }
    let subkey = to_wide(RUN_SUBKEY);
    let value_name = to_wide(VALUE_NAME);
    let mut hkey = HKEY::default();
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if rc != ERROR_SUCCESS {
        return false;
    }
    let mut size: u32 = 0;
    let query_rc = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    query_rc == ERROR_SUCCESS && size > 0
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    if enabled && is_process_elevated() {
        if let Ok(exe) = std::env::current_exe() {
            let tr = format!("\"{}\" --minimized --no-elevate", exe.display());
            let status = Command::new("schtasks.exe")
                .args([
                    "/Create",
                    "/TN",
                    VALUE_NAME,
                    "/TR",
                    &tr,
                    "/SC",
                    "ONLOGON",
                    "/RL",
                    "HIGHEST",
                    "/F",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            if let Ok(st) = status {
                if st.success() {
                    let _ = set_registry_run(false);
                    return Ok(());
                }
            }
        }
    }

    if !enabled && is_process_elevated() {
        let _ = Command::new("schtasks.exe")
            .args(["/Delete", "/TN", VALUE_NAME, "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }

    set_registry_run(enabled)
}

fn set_registry_run(enabled: bool) -> Result<(), String> {
    let subkey = to_wide(RUN_SUBKEY);
    let value_name = to_wide(VALUE_NAME);
    let mut hkey = HKEY::default();
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(format!("RegOpenKeyExW failed: {:?}", rc));
    }

    let result: WIN32_ERROR = if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("current_exe failed: {e}"))?;
        let cmd = format!("\"{}\" --minimized", exe.display());
        let wide = to_wide(&cmd);
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
        };
        unsafe { RegSetValueExW(hkey, PCWSTR(value_name.as_ptr()), 0, REG_SZ, Some(bytes)) }
    } else {
        let del = unsafe { RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr())) };
        if del == ERROR_SUCCESS || del.0 == 2 {
            ERROR_SUCCESS
        } else {
            del
        }
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }

    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("Registry update failed: {:?}", result))
    }
}
