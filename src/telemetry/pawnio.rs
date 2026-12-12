use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, StartServiceW, SC_MANAGER_CONNECT,
    SERVICE_QUERY_STATUS, SERVICE_START,
};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcess, OpenProcessToken, ReleaseMutex, WaitForSingleObject,
};
use windows::Win32::System::IO::DeviceIoControl;

const AMD_FAMILY17_BIN: &[u8] = include_bytes!("pawnio/AMDFamily17.bin");
const INTEL_MSR_BIN: &[u8] = include_bytes!("pawnio/IntelMSR.bin");

// CTL_CODE(DeviceType = 41394 (0xA1B2), Function, METHOD_BUFFERED = 0, FILE_ANY_ACCESS = 0)
const IOCTL_PIO_LOAD_BINARY: u32 = (41394u32 << 16) | (0x821u32 << 2); // 0xA1B2_2084
const IOCTL_PIO_EXECUTE_FN: u32 = (41394u32 << 16) | (0x841u32 << 2); // 0xA1B2_2104
const FN_NAME_LENGTH: usize = 32;

// AMD Family 17h..1Ah (Zen 1 / Zen+ / Zen 2 / Zen 3 / Zen 4 / Zen 5) registers
const AMD_SMN_THM_TCON_CUR_TMP: u64 = 0x0005_9800;
const AMD_MSR_PWR_UNIT: u64 = 0xC001_0299;
const AMD_MSR_PKG_ENERGY_STAT: u64 = 0xC001_029B;

// Intel Thermal & RAPL MSRs
const INTEL_MSR_TEMPERATURE_TARGET: u64 = 0x0000_01A2;
const INTEL_MSR_PACKAGE_THERM_STATUS: u64 = 0x0000_01B1;
const INTEL_MSR_THERM_STATUS: u64 = 0x0000_019C;
const INTEL_MSR_RAPL_POWER_UNIT: u64 = 0x0000_0606;
const INTEL_MSR_PKG_ENERGY_STATUS: u64 = 0x0000_0611;

const ACCESS_GENERIC_RW: u32 = 0xC000_0000; // GENERIC_READ | GENERIC_WRITE

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn is_process_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

fn try_start_pawnio_service() {
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return;
        };
        let svc_name = to_wide("PawnIO");
        if let Ok(svc) = OpenServiceW(
            scm,
            PCWSTR(svc_name.as_ptr()),
            SERVICE_START | SERVICE_QUERY_STATUS,
        ) {
            let _ = StartServiceW(svc, None);
            let _ = CloseServiceHandle(svc);
        }
        let _ = CloseServiceHandle(scm);
    }
}

struct PawnIoHandle {
    handle: HANDLE,
}

unsafe impl Send for PawnIoHandle {}

impl PawnIoHandle {
    fn open() -> Option<Self> {
        if let Some(h) = Self::try_open_paths() {
            return Some(Self { handle: h });
        }
        if is_process_elevated() {
            try_start_pawnio_service();
            std::thread::sleep(Duration::from_millis(40));
            if let Some(h) = Self::try_open_paths() {
                return Some(Self { handle: h });
            }
        }
        None
    }

    fn try_open_paths() -> Option<HANDLE> {
        for path in ["\\\\?\\GLOBALROOT\\Device\\PawnIO", "\\\\.\\PawnIO"] {
            let wpath = to_wide(path);
            let res = unsafe {
                CreateFileW(
                    PCWSTR(wpath.as_ptr()),
                    ACCESS_GENERIC_RW,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
            };
            if let Ok(h) = res {
                if !h.is_invalid() && h != INVALID_HANDLE_VALUE {
                    return Some(h);
                }
            }
        }
        None
    }

    fn load_module(&self, module_bytes: &[u8]) -> bool {
        let mut returned = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_PIO_LOAD_BINARY,
                Some(module_bytes.as_ptr() as *const c_void),
                module_bytes.len() as u32,
                None,
                0,
                Some(&mut returned),
                None,
            )
            .is_ok()
        }
    }

    fn execute(&self, fn_name: &str, in_args: &[u64], out_args: &mut [u64]) -> bool {
        let name_bytes = fn_name.as_bytes();
        if name_bytes.len() >= FN_NAME_LENGTH {
            return false;
        }
        let in_total_len = FN_NAME_LENGTH + in_args.len() * std::mem::size_of::<u64>();
        let mut in_buf = vec![0u8; in_total_len];
        in_buf[..name_bytes.len()].copy_from_slice(name_bytes);
        for (i, &arg) in in_args.iter().enumerate() {
            let off = FN_NAME_LENGTH + i * 8;
            in_buf[off..off + 8].copy_from_slice(&arg.to_le_bytes());
        }

        let out_byte_len = std::mem::size_of_val(out_args) as u32;
        let out_ptr = if out_args.is_empty() {
            None
        } else {
            Some(out_args.as_mut_ptr() as *mut c_void)
        };
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_PIO_EXECUTE_FN,
                Some(in_buf.as_ptr() as *const c_void),
                in_buf.len() as u32,
                out_ptr,
                out_byte_len,
                Some(&mut returned),
                None,
            )
            .is_ok()
        };
        ok && returned >= out_byte_len
    }
}

impl Drop for PawnIoHandle {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

enum CpuArchKind {
    AmdZen { tctl_offset_c: f32 },
    Intel { tj_max_c: f32 },
}

pub struct PawnIoCpuReader {
    pio: PawnIoHandle,
    kind: CpuArchKind,
    pci_mutex: Option<HANDLE>,
    energy_unit_j: f64,
    prev_energy_ticks: Option<(u32, Instant)>,
    last_power_w: Option<f32>,
}

unsafe impl Send for PawnIoCpuReader {}

impl Drop for PawnIoCpuReader {
    fn drop(&mut self) {
        if let Some(m) = self.pci_mutex.take() {
            if !m.is_invalid() {
                unsafe {
                    let _ = CloseHandle(m);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PawnIoCpuSample {
    pub temp_c: Option<f32>,
    pub power_w: Option<f32>,
}

impl PawnIoCpuReader {
    pub fn try_new(cpu_brand: &str) -> Option<Self> {
        // 1. Try AMD Family 17h..1Ah module first
        if let Some(pio) = PawnIoHandle::open() {
            if pio.load_module(AMD_FAMILY17_BIN) {
                let energy_unit_j = read_rapl_energy_unit(&pio, AMD_MSR_PWR_UNIT);
                let mut reader = Self {
                    pio,
                    kind: CpuArchKind::AmdZen {
                        tctl_offset_c: amd_tctl_offset(cpu_brand),
                    },
                    pci_mutex: open_pci_access_mutex(),
                    energy_unit_j,
                    prev_energy_ticks: None,
                    last_power_w: None,
                };
                reader.prime_initial_power();
                return Some(reader);
            }
        }

        // 2. Fallback to Intel MSR module
        if let Some(pio) = PawnIoHandle::open() {
            if pio.load_module(INTEL_MSR_BIN) {
                let tj_max_c = read_intel_tj_max(&pio);
                let energy_unit_j = read_rapl_energy_unit(&pio, INTEL_MSR_RAPL_POWER_UNIT);
                let mut reader = Self {
                    pio,
                    kind: CpuArchKind::Intel { tj_max_c },
                    pci_mutex: None,
                    energy_unit_j,
                    prev_energy_ticks: None,
                    last_power_w: None,
                };
                reader.prime_initial_power();
                return Some(reader);
            }
        }

        None
    }

    fn prime_initial_power(&mut self) {
        if let Some(t0) = self.read_energy_ticks() {
            let at0 = Instant::now();
            std::thread::sleep(Duration::from_millis(45));
            if let Some(t1) = self.read_energy_ticks() {
                let at1 = Instant::now();
                let dt = at1.duration_since(at0).as_secs_f64();
                self.last_power_w = compute_rapl_watts(t0, t1, self.energy_unit_j, dt);
                self.prev_energy_ticks = Some((t1, at1));
            } else {
                self.prev_energy_ticks = Some((t0, at0));
            }
        }
    }

    pub fn sample(&mut self) -> PawnIoCpuSample {
        let temp_c = self.read_temp_c();
        let power_w = self.sample_power_w();
        PawnIoCpuSample { temp_c, power_w }
    }

    fn read_temp_c(&self) -> Option<f32> {
        match self.kind {
            CpuArchKind::AmdZen { tctl_offset_c } => {
                let mut out = [0u64; 1];
                let ok = self.with_pci_lock(|| {
                    self.pio
                        .execute("ioctl_read_smn", &[AMD_SMN_THM_TCON_CUR_TMP], &mut out)
                });
                if !ok {
                    return None;
                }
                decode_amd_smn_temp_c(out[0] as u32, tctl_offset_c)
            }
            CpuArchKind::Intel { tj_max_c } => {
                let mut out = [0u64; 1];
                if self
                    .pio
                    .execute("ioctl_read_msr", &[INTEL_MSR_PACKAGE_THERM_STATUS], &mut out)
                {
                    if let Some(t) = decode_intel_therm_status_c(out[0], tj_max_c) {
                        return Some(t);
                    }
                }
                if self
                    .pio
                    .execute("ioctl_read_msr", &[INTEL_MSR_THERM_STATUS], &mut out)
                {
                    return decode_intel_therm_status_c(out[0], tj_max_c);
                }
                None
            }
        }
    }

    fn read_energy_ticks(&self) -> Option<u32> {
        let msr = match self.kind {
            CpuArchKind::AmdZen { .. } => AMD_MSR_PKG_ENERGY_STAT,
            CpuArchKind::Intel { .. } => INTEL_MSR_PKG_ENERGY_STATUS,
        };
        let mut out = [0u64; 1];
        if self.pio.execute("ioctl_read_msr", &[msr], &mut out) {
            let ticks = (out[0] & 0xFFFF_FFFF) as u32;
            if ticks != 0 {
                return Some(ticks);
            }
        }
        None
    }

    fn sample_power_w(&mut self) -> Option<f32> {
        let now = Instant::now();
        let cur_ticks = self.read_energy_ticks()?;
        if let Some((prev_ticks, prev_at)) = self.prev_energy_ticks {
            let dt = now.duration_since(prev_at).as_secs_f64();
            if dt < 0.025 {
                return self.last_power_w;
            }
            let watts = compute_rapl_watts(prev_ticks, cur_ticks, self.energy_unit_j, dt);
            self.prev_energy_ticks = Some((cur_ticks, now));
            if watts.is_some() {
                self.last_power_w = watts;
            }
            self.last_power_w
        } else {
            self.prev_energy_ticks = Some((cur_ticks, now));
            self.last_power_w
        }
    }

    fn with_pci_lock<F: FnOnce() -> bool>(&self, f: F) -> bool {
        if let Some(m) = self.pci_mutex {
            let wait = unsafe { WaitForSingleObject(m, 50) };
            let acquired = wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED;
            let res = f();
            if acquired {
                unsafe {
                    let _ = ReleaseMutex(m);
                }
            }
            res
        } else {
            f()
        }
    }
}

fn open_pci_access_mutex() -> Option<HANDLE> {
    for name in ["Global\\Access_PCI", "Local\\Access_PCI"] {
        let wname = to_wide(name);
        if let Ok(h) = unsafe { CreateMutexW(None, false, PCWSTR(wname.as_ptr())) } {
            if !h.is_invalid() {
                return Some(h);
            }
        }
    }
    None
}

fn read_rapl_energy_unit(pio: &PawnIoHandle, msr: u64) -> f64 {
    let mut out = [0u64; 1];
    if pio.execute("ioctl_read_msr", &[msr], &mut out) {
        let esu = ((out[0] >> 8) & 0x1F) as i32;
        if esu > 0 {
            return 0.5_f64.powi(esu);
        }
    }
    // Standard AMD/Intel default ESU = 16 (15.2587890625 uJ)
    0.5_f64.powi(16)
}

fn read_intel_tj_max(pio: &PawnIoHandle) -> f32 {
    let mut out = [0u64; 1];
    if pio.execute("ioctl_read_msr", &[INTEL_MSR_TEMPERATURE_TARGET], &mut out) {
        let tj = ((out[0] >> 16) & 0xFF) as f32;
        if (60.0..=125.0).contains(&tj) {
            return tj;
        }
    }
    100.0
}

pub fn amd_tctl_offset(brand: &str) -> f32 {
    let u = brand.to_ascii_uppercase();
    if u.contains("1600X") || u.contains("1700X") || u.contains("1800X") {
        20.0
    } else if u.contains("2700X") {
        10.0
    } else if u.contains("1900X")
        || u.contains("1920X")
        || u.contains("1950X")
        || u.contains("2920X")
        || u.contains("2950X")
        || u.contains("2970WX")
        || u.contains("2990WX")
    {
        27.0
    } else {
        0.0
    }
}

pub fn decode_amd_smn_temp_c(raw: u32, tctl_offset_c: f32) -> Option<f32> {
    if raw == 0 || raw == 0xFFFF_FFFF {
        return None;
    }
    let mut temp_c = ((raw >> 21) & 0x7FF) as f32 * 0.125;
    if (raw & 0x0008_0000) != 0 {
        temp_c -= 49.0;
    }
    temp_c -= tctl_offset_c;
    if (5.0..125.0).contains(&temp_c) {
        Some(temp_c)
    } else {
        None
    }
}

pub fn decode_intel_therm_status_c(raw: u64, tj_max_c: f32) -> Option<f32> {
    if (raw & 0x8000_0000) == 0 {
        return None;
    }
    let delta = ((raw >> 16) & 0x7F) as f32;
    let temp_c = tj_max_c - delta;
    if (5.0..125.0).contains(&temp_c) {
        Some(temp_c)
    } else {
        None
    }
}

pub fn compute_rapl_watts(prev_ticks: u32, cur_ticks: u32, energy_unit_j: f64, dt_secs: f64) -> Option<f32> {
    if dt_secs <= 0.001 {
        return None;
    }
    let delta_ticks = cur_ticks.wrapping_sub(prev_ticks);
    if delta_ticks == 0 {
        return None;
    }
    let watts = (delta_ticks as f64 * energy_unit_j) / dt_secs;
    if (0.2..500.0).contains(&watts) {
        Some(watts as f32)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amd_smn_temp_decoding_works() {
        // Example: 52.5°C -> 52.5 / 0.125 = 420 -> 420 << 21 = 0x3480_0000
        let raw_52_5 = 420u32 << 21;
        let t = decode_amd_smn_temp_c(raw_52_5, 0.0).unwrap();
        assert!((t - 52.5).abs() < 0.01);

        // With -49°C range bit (bit 19 = 0x0008_0000): (101.0 / 0.125 = 808) -> 101.0 - 49.0 = 52.0°C
        let raw_shifted = (808u32 << 21) | 0x0008_0000;
        let t2 = decode_amd_smn_temp_c(raw_shifted, 0.0).unwrap();
        assert!((t2 - 52.0).abs() < 0.01);

        // Ryzen 5 3600 has 0°C offset; Ryzen 7 2700X has 10°C offset
        assert_eq!(amd_tctl_offset("AMD Ryzen 5 3600 6-Core Processor"), 0.0);
        assert_eq!(amd_tctl_offset("AMD Ryzen 7 2700X Eight-Core Processor"), 10.0);
    }

    #[test]
    fn rapl_wrapping_watts_calculation_works() {
        let unit = 0.5_f64.powi(16); // 15.2587890625e-6 J
        // ~35.0 W over 1.0 s -> 35.0 / unit = 2_293_760 ticks
        let prev = u32::MAX - 1_000_000;
        let cur = prev.wrapping_add(2_293_760);
        let w = compute_rapl_watts(prev, cur, unit, 1.0).unwrap();
        assert!((w - 35.0).abs() < 0.05);
    }
}
