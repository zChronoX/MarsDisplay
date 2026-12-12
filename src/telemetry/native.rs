use libloading::{Library, Symbol};
use std::ffi::{c_char, c_double, c_long, c_void};
use std::time::Instant;
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, Networks, RefreshKind, System};

#[derive(Debug, Clone, Default)]
pub struct NativeMetrics {
    pub cpu_usage_pct: f32,
    pub cpu_freq_mhz: Option<u32>,
    pub pdh_temp_c: Option<f32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_usage_pct: f32,
    pub disk_label: String,
    pub disk_used_gb: f32,
    pub disk_total_gb: f32,
    pub disk_usage_pct: f32,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
}

pub struct NativeCollector {
    sys: System,
    cpu_brand: String,
    networks: Networks,
    disks: Disks,
    pdh: Option<PdhThermalReader>,
    last_net_sample: Instant,
    last_disk_sample: Instant,
    cached_disk: (String, f32, f32, f32),
}

impl NativeCollector {
    pub fn new() -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        sys.refresh_cpu_all();
        sys.refresh_memory();
        let cpu_brand = sys
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_default();
        let networks = Networks::new_with_refreshed_list();
        let disks = Disks::new_with_refreshed_list();
        let cached_disk = pick_primary_disk(&disks);
        let pdh = PdhThermalReader::try_new();
        Self {
            sys,
            cpu_brand,
            networks,
            disks,
            pdh,
            last_net_sample: Instant::now(),
            last_disk_sample: Instant::now(),
            cached_disk,
        }
    }

    pub fn cpu_brand(&self) -> &str {
        &self.cpu_brand
    }

    pub fn sample(&mut self) -> NativeMetrics {
        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.networks.refresh(true);

        if self.last_disk_sample.elapsed().as_secs() >= 10 {
            self.disks.refresh(true);
            self.cached_disk = pick_primary_disk(&self.disks);
            self.last_disk_sample = Instant::now();
        }

        let now = Instant::now();
        let elapsed = now.duration_since(self.last_net_sample).as_secs_f32().max(0.1);
        self.last_net_sample = now;

        let cpu_usage_pct = self.sys.global_cpu_usage().clamp(0.0, 100.0);
        let cpus = self.sys.cpus();
        let cpu_freq_mhz = if cpus.is_empty() {
            None
        } else {
            let sum: u64 = cpus.iter().map(|c| c.frequency()).sum();
            let avg = (sum / cpus.len() as u64) as u32;
            if avg > 0 { Some(avg) } else { None }
        };
        let pdh_temp_c = self.pdh.as_ref().and_then(|p| p.read_temp_c());

        let total_mem = self.sys.total_memory() as f64;
        let used_mem = self.sys.used_memory() as f64;
        let gb = 1024.0 * 1024.0 * 1024.0;
        let ram_total_gb = (total_mem / gb) as f32;
        let ram_used_gb = (used_mem / gb) as f32;
        let ram_usage_pct = if total_mem > 0.0 {
            ((used_mem / total_mem) * 100.0) as f32
        } else {
            0.0
        };

        let mut rx_bytes: u64 = 0;
        let mut tx_bytes: u64 = 0;
        for (name, data) in &self.networks {
            let lower = name.to_ascii_lowercase();
            if lower.contains("loopback") {
                continue;
            }
            rx_bytes = rx_bytes.saturating_add(data.received());
            tx_bytes = tx_bytes.saturating_add(data.transmitted());
        }

        NativeMetrics {
            cpu_usage_pct,
            cpu_freq_mhz,
            pdh_temp_c,
            ram_used_gb,
            ram_total_gb,
            ram_usage_pct: ram_usage_pct.clamp(0.0, 100.0),
            disk_label: self.cached_disk.0.clone(),
            disk_used_gb: self.cached_disk.1,
            disk_total_gb: self.cached_disk.2,
            disk_usage_pct: self.cached_disk.3,
            net_down_kbps: (rx_bytes as f32 / 1024.0) / elapsed,
            net_up_kbps: (tx_bytes as f32 / 1024.0) / elapsed,
        }
    }
}

fn pick_primary_disk(disks: &Disks) -> (String, f32, f32, f32) {
    let gb = 1024.0 * 1024.0 * 1024.0;
    let best = disks
        .iter()
        .find(|d| {
            let m = d.mount_point().to_string_lossy();
            m.eq_ignore_ascii_case("C:\\") || m.eq_ignore_ascii_case("C:")
        })
        .or_else(|| disks.iter().max_by_key(|d| d.total_space()));

    if let Some(d) = best {
        let total = d.total_space() as f64;
        let avail = d.available_space() as f64;
        let used = (total - avail).max(0.0);
        let pct = if total > 0.0 {
            ((used / total) * 100.0) as f32
        } else {
            0.0
        };
        let label = d
            .mount_point()
            .to_string_lossy()
            .trim_end_matches('\\')
            .to_string();
        let label = if label.is_empty() {
            "Disco".to_string()
        } else {
            label
        };
        (
            label,
            (used / gb) as f32,
            (total / gb) as f32,
            pct.clamp(0.0, 100.0),
        )
    } else {
        ("C:".to_string(), 0.0, 0.0, 0.0)
    }
}

// ---------------------------------------------------------------------------
// Dynamic PDH Thermal Zone fallback (user-mode, no admin required)
// ---------------------------------------------------------------------------

#[repr(C)]
struct PdhFmtCountervalue {
    c_status: u32,
    double_value: c_double,
}

type FnPdhOpenQueryA = unsafe extern "system" fn(*const c_char, usize, *mut *mut c_void) -> c_long;
type FnPdhAddEnglishCounterA =
    unsafe extern "system" fn(*mut c_void, *const c_char, usize, *mut *mut c_void) -> c_long;
type FnPdhCollectQueryData = unsafe extern "system" fn(*mut c_void) -> c_long;
type FnPdhGetFormattedCounterValue =
    unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut PdhFmtCountervalue) -> c_long;
type FnPdhCloseQuery = unsafe extern "system" fn(*mut c_void) -> c_long;

const PDH_FMT_DOUBLE: u32 = 0x0000_0200;

struct PdhThermalReader {
    _lib: Library,
    query: *mut c_void,
    counter: *mut c_void,
    collect: FnPdhCollectQueryData,
    get_val: FnPdhGetFormattedCounterValue,
    close_query: FnPdhCloseQuery,
}

unsafe impl Send for PdhThermalReader {}

impl PdhThermalReader {
    fn try_new() -> Option<Self> {
        let lib = unsafe { Library::new("pdh.dll").ok()? };
        unsafe {
            let open: Symbol<FnPdhOpenQueryA> = lib.get(b"PdhOpenQueryA\0").ok()?;
            let add: Symbol<FnPdhAddEnglishCounterA> =
                lib.get(b"PdhAddEnglishCounterA\0").ok()?;
            let collect: Symbol<FnPdhCollectQueryData> = lib.get(b"PdhCollectQueryData\0").ok()?;
            let get_val: Symbol<FnPdhGetFormattedCounterValue> =
                lib.get(b"PdhGetFormattedCounterValue\0").ok()?;
            let close_query: Symbol<FnPdhCloseQuery> = lib.get(b"PdhCloseQuery\0").ok()?;

            let mut query: *mut c_void = std::ptr::null_mut();
            if open(std::ptr::null(), 0, &mut query) != 0 || query.is_null() {
                return None;
            }
            let path = b"\\Thermal Zone Information(*)\\Temperature\0";
            let mut counter: *mut c_void = std::ptr::null_mut();
            if add(query, path.as_ptr() as *const c_char, 0, &mut counter) != 0 || counter.is_null()
            {
                let _ = close_query(query);
                return None;
            }
            let _ = collect(query);

            Some(Self {
                collect: *collect,
                get_val: *get_val,
                close_query: *close_query,
                query,
                counter,
                _lib: lib,
            })
        }
    }

    fn read_temp_c(&self) -> Option<f32> {
        unsafe {
            if (self.collect)(self.query) != 0 {
                return None;
            }
            let mut val = PdhFmtCountervalue {
                c_status: 0,
                double_value: 0.0,
            };
            if (self.get_val)(self.counter, PDH_FMT_DOUBLE, std::ptr::null_mut(), &mut val) != 0 {
                return None;
            }
            let c = if val.double_value > 200.0 {
                val.double_value - 273.15
            } else {
                val.double_value
            };
            if (15.0..115.0).contains(&c) {
                Some(c as f32)
            } else {
                None
            }
        }
    }
}

impl Drop for PdhThermalReader {
    fn drop(&mut self) {
        if !self.query.is_null() {
            unsafe {
                let _ = (self.close_query)(self.query);
            }
        }
    }
}
