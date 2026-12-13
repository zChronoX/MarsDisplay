use libloading::{Library, Symbol};
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};

type NvmlDevice = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NvmlUtilization {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

type FnInit = unsafe extern "C" fn() -> c_int;
type FnShutdown = unsafe extern "C" fn() -> c_int;
type FnGetCount = unsafe extern "C" fn(*mut c_uint) -> c_int;
type FnGetHandle = unsafe extern "C" fn(c_uint, *mut NvmlDevice) -> c_int;
type FnGetName = unsafe extern "C" fn(NvmlDevice, *mut c_char, c_uint) -> c_int;
type FnGetTemp = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> c_int;
type FnGetUtil = unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> c_int;
type FnGetMem = unsafe extern "C" fn(NvmlDevice, *mut NvmlMemory) -> c_int;
type FnGetPower = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> c_int;
type FnGetClock = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> c_int;
type FnGetU32 = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> c_int;

const NVML_CLOCK_GRAPHICS: c_uint = 0;
const NVML_CLOCK_MEM: c_uint = 2;

#[derive(Debug, Clone, Default)]
pub struct NvmlMetrics {
    pub name: String,
    pub usage_pct: Option<f32>,
    pub temp_c: Option<f32>,
    pub vram_used_mb: Option<u64>,
    pub vram_total_mb: Option<u64>,
    pub power_w: Option<f32>,
    pub clock_mhz: Option<u32>,
    pub mem_clock_mhz: Option<u32>,
}

pub struct NvmlCollector {
    _lib: Library,
    device: NvmlDevice,
    name: String,
    fn_shutdown: Option<FnShutdown>,
    fn_get_temp: Option<FnGetTemp>,
    fn_get_util: Option<FnGetUtil>,
    fn_get_mem: Option<FnGetMem>,
    fn_get_power: Option<FnGetPower>,
    fn_get_clock: Option<FnGetClock>,
    /// "PCIe 3.0 x16": generazione e larghezza massime del collegamento (a riposo la GPU
    /// scende a 1.0, quindi la velocità attuale confonderebbe)
    pub bus: Option<String>,
}

unsafe impl Send for NvmlCollector {}

impl NvmlCollector {
    pub fn try_new() -> Option<Self> {
        let lib = unsafe {
            Library::new("nvml.dll")
                .or_else(|_| Library::new(r"C:\Windows\System32\nvml.dll"))
                .or_else(|_| Library::new(r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll"))
                .ok()?
        };

        unsafe {
            let init: Symbol<FnInit> = lib.get(b"nvmlInit_v2\0").ok()?;
            if init() != 0 {
                return None;
            }
            let shutdown = lib.get::<FnShutdown>(b"nvmlShutdown\0").ok().map(|s| *s);
            let get_count: Symbol<FnGetCount> = match lib.get(b"nvmlDeviceGetCount_v2\0") {
                Ok(s) => s,
                Err(_) => {
                    if let Some(f) = shutdown {
                        let _ = f();
                    }
                    return None;
                }
            };
            let mut count: c_uint = 0;
            if get_count(&mut count) != 0 || count == 0 {
                if let Some(f) = shutdown {
                    let _ = f();
                }
                return None;
            }
            let get_handle: Symbol<FnGetHandle> = match lib.get(b"nvmlDeviceGetHandleByIndex_v2\0")
            {
                Ok(s) => s,
                Err(_) => {
                    if let Some(f) = shutdown {
                        let _ = f();
                    }
                    return None;
                }
            };
            let mut device: NvmlDevice = std::ptr::null_mut();
            if get_handle(0, &mut device) != 0 || device.is_null() {
                if let Some(f) = shutdown {
                    let _ = f();
                }
                return None;
            }

            let mut name_buf = [0 as c_char; 96];
            let name = if let Ok(get_name) = lib.get::<FnGetName>(b"nvmlDeviceGetName\0") {
                if get_name(device, name_buf.as_mut_ptr(), name_buf.len() as c_uint) == 0 {
                    CStr::from_ptr(name_buf.as_ptr())
                        .to_string_lossy()
                        .trim()
                        .to_string()
                } else {
                    "NVIDIA GPU".to_string()
                }
            } else {
                "NVIDIA GPU".to_string()
            };

            let fn_get_temp = lib
                .get::<FnGetTemp>(b"nvmlDeviceGetTemperature\0")
                .ok()
                .map(|s| *s);
            let fn_get_util = lib
                .get::<FnGetUtil>(b"nvmlDeviceGetUtilizationRates\0")
                .ok()
                .map(|s| *s);
            let fn_get_mem = lib
                .get::<FnGetMem>(b"nvmlDeviceGetMemoryInfo\0")
                .ok()
                .map(|s| *s);
            let fn_get_power = lib
                .get::<FnGetPower>(b"nvmlDeviceGetPowerUsage\0")
                .ok()
                .map(|s| *s);
            let fn_get_clock = lib
                .get::<FnGetClock>(b"nvmlDeviceGetClockInfo\0")
                .ok()
                .map(|s| *s);
            let read_u32 = |sym: &[u8]| {
                let f = lib.get::<FnGetU32>(sym).ok()?;
                let mut v: c_uint = 0;
                (f(device, &mut v) == 0 && v > 0).then_some(v)
            };
            let bus = match (
                read_u32(b"nvmlDeviceGetMaxPcieLinkGeneration\0"),
                read_u32(b"nvmlDeviceGetMaxPcieLinkWidth\0"),
            ) {
                (Some(g), Some(w)) => Some(format!("PCIe {g}.0 x{w}")),
                (Some(g), None) => Some(format!("PCIe {g}.0")),
                _ => None,
            };

            Some(Self {
                _lib: lib,
                device,
                name,
                fn_shutdown: shutdown,
                fn_get_temp,
                fn_get_util,
                fn_get_mem,
                fn_get_power,
                fn_get_clock,
                bus,
            })
        }
    }

    pub fn sample(&self) -> NvmlMetrics {
        let mut out = NvmlMetrics {
            name: self.name.clone(),
            ..Default::default()
        };
        unsafe {
            if let Some(f) = self.fn_get_temp {
                let mut temp: c_uint = 0;
                if f(self.device, 0, &mut temp) == 0 {
                    out.temp_c = Some(temp as f32);
                }
            }
            if let Some(f) = self.fn_get_util {
                let mut util = NvmlUtilization::default();
                if f(self.device, &mut util) == 0 {
                    out.usage_pct = Some((util.gpu as f32).clamp(0.0, 100.0));
                }
            }
            if let Some(f) = self.fn_get_mem {
                let mut mem = NvmlMemory::default();
                if f(self.device, &mut mem) == 0 {
                    out.vram_used_mb = Some(mem.used / (1024 * 1024));
                    out.vram_total_mb = Some(mem.total / (1024 * 1024));
                }
            }
            if let Some(f) = self.fn_get_clock {
                let mut mhz: c_uint = 0;
                if f(self.device, NVML_CLOCK_GRAPHICS, &mut mhz) == 0 && mhz > 0 {
                    out.clock_mhz = Some(mhz);
                }
                let mut mhz: c_uint = 0;
                if f(self.device, NVML_CLOCK_MEM, &mut mhz) == 0 && mhz > 0 {
                    out.mem_clock_mhz = Some(mhz);
                }
            }
            if let Some(f) = self.fn_get_power {
                let mut mw: c_uint = 0;
                if f(self.device, &mut mw) == 0 {
                    out.power_w = Some(mw as f32 / 1000.0);
                }
            }
        }
        out
    }
}

impl Drop for NvmlCollector {
    fn drop(&mut self) {
        if let Some(f) = self.fn_shutdown {
            unsafe {
                let _ = f();
            }
        }
    }
}
