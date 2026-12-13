//! Metriche di sistema lette direttamente dalle API di Windows, senza `sysinfo`:
//! carico e frequenza CPU (PDH, gli stessi contatori di Gestione attività), RAM, disco C: e rete.

use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfEntry2, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_ROW2,
    MIB_IF_TABLE2,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE,
};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Debug, Clone, Default)]
pub struct SystemMetrics {
    pub cpu_usage_pct: f32,
    pub cpu_freq_mhz: Option<u32>,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_usage_pct: f32,
    pub disk_used_gb: f32,
    pub disk_total_gb: f32,
    pub disk_usage_pct: f32,
    pub net_down_kbps: f32,
    pub net_up_kbps: f32,
}

pub struct SystemCollector {
    pdh: Option<CpuCounters>,
    prev_times: Option<(u64, u64)>,
    net: NetCounter,
    disk: (f32, f32, f32),
    last_disk: Option<Instant>,
}

impl SystemCollector {
    pub fn new() -> Self {
        Self {
            pdh: CpuCounters::new(),
            prev_times: None,
            net: NetCounter::new(),
            disk: (0.0, 0.0, 0.0),
            last_disk: None,
        }
    }

    pub fn sample(&mut self) -> SystemMetrics {
        let pdh = self.pdh.as_ref().and_then(|p| p.read());
        // "% Processor Utility" è il valore di Gestione attività; senza PDH si usa GetSystemTimes
        let fallback_usage = self.cpu_usage_from_times();
        let cpu_usage_pct = pdh
            .and_then(|p| p.utility_pct)
            .or(fallback_usage)
            .unwrap_or(0.0)
            .clamp(0.0, 100.0);
        let cpu_freq_mhz = pdh.and_then(|p| p.freq_mhz);

        let (ram_used_gb, ram_total_gb, ram_usage_pct) = memory();

        if self.last_disk.is_none_or(|t| t.elapsed().as_secs() >= 30) {
            self.last_disk = Some(Instant::now());
            if let Some(d) = disk_c() {
                self.disk = d;
            }
        }
        let (net_down_kbps, net_up_kbps) = self.net.sample();

        SystemMetrics {
            cpu_usage_pct,
            cpu_freq_mhz,
            ram_used_gb,
            ram_total_gb,
            ram_usage_pct,
            disk_used_gb: self.disk.0,
            disk_total_gb: self.disk.1,
            disk_usage_pct: self.disk.2,
            net_down_kbps,
            net_up_kbps,
        }
    }

    fn cpu_usage_from_times(&mut self) -> Option<f32> {
        let (mut idle, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let ft = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        let (idle, busy_total) = (ft(idle), ft(kernel) + ft(user)); // kernel include idle
        let prev = self.prev_times.replace((idle, busy_total));
        let (pi, pt) = prev?;
        let dt = busy_total.saturating_sub(pt);
        (dt > 0).then(|| (1.0 - idle.saturating_sub(pi) as f64 / dt as f64) as f32 * 100.0)
    }
}

// ----------------------------------------------------------------------------------- PDH

#[derive(Clone, Copy)]
struct CpuReading {
    utility_pct: Option<f32>,
    freq_mhz: Option<u32>,
}

/// Una sola query PDH per carico e frequenza reale: frequenza = base × "% Processor Performance".
struct CpuCounters {
    query: isize,
    utility: Option<isize>,
    perf: Option<isize>,
    base_freq: Option<isize>,
}

impl CpuCounters {
    fn new() -> Option<Self> {
        unsafe {
            let mut query = 0isize;
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let add = |path: PCWSTR| {
                let mut c = 0isize;
                (PdhAddEnglishCounterW(query, path, 0, &mut c) == 0).then_some(c)
            };
            let me = Self {
                query,
                utility: add(w!("\\Processor Information(_Total)\\% Processor Utility")),
                perf: add(w!(
                    "\\Processor Information(_Total)\\% Processor Performance"
                )),
                base_freq: add(w!("\\Processor Information(_Total)\\Processor Frequency")),
            };
            // I contatori "rate" vogliono due campioni: il primo fa da riferimento
            let _ = PdhCollectQueryData(query);
            Some(me)
        }
    }

    fn value(counter: Option<isize>) -> Option<f64> {
        let mut v = PDH_FMT_COUNTERVALUE::default();
        let rc = unsafe { PdhGetFormattedCounterValue(counter?, PDH_FMT_DOUBLE, None, &mut v) };
        let x = unsafe { v.Anonymous.doubleValue };
        (rc == 0 && x.is_finite()).then_some(x)
    }

    fn read(&self) -> Option<CpuReading> {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let utility_pct = Self::value(self.utility).map(|v| v as f32);
        let freq_mhz = match (Self::value(self.base_freq), Self::value(self.perf)) {
            (Some(base), Some(perf)) if base > 100.0 && (1.0..400.0).contains(&perf) => {
                Some((base * perf / 100.0).round() as u32)
            }
            _ => None,
        };
        Some(CpuReading {
            utility_pct,
            freq_mhz,
        })
    }
}

impl Drop for CpuCounters {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.query);
        }
    }
}

// ----------------------------------------------------------------------------- RAM, disco

fn memory() -> (f32, f32, f32) {
    let mut m = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() || m.ullTotalPhys == 0 {
        return (0.0, 0.0, 0.0);
    }
    let total = m.ullTotalPhys as f64;
    let used = total - m.ullAvailPhys as f64;
    (
        (used / GIB) as f32,
        (total / GIB) as f32,
        (used / total * 100.0) as f32,
    )
}

/// (usati GB, totali GB, %) del disco C:, letti ogni 30 s.
fn disk_c() -> Option<(f32, f32, f32)> {
    let (mut free_caller, mut total, mut free) = (0u64, 0u64, 0u64);
    unsafe {
        GetDiskFreeSpaceExW(
            w!("C:\\"),
            Some(&mut free_caller),
            Some(&mut total),
            Some(&mut free),
        )
    }
    .ok()?;
    if total == 0 {
        return None;
    }
    let used = total.saturating_sub(free) as f64;
    Some((
        (used / GIB) as f32,
        (total as f64 / GIB) as f32,
        (used / total as f64 * 100.0) as f32,
    ))
}

// ---------------------------------------------------------------------------------- Rete

/// Somma i byte delle sole schede fisiche attive. Le interfacce "filtro" e quelle virtuali
/// (WFP, Hyper-V, VPN) ripetono lo stesso traffico: contarle tutte raddoppiava la velocità.
struct NetCounter {
    indexes: Vec<u32>,
    last_scan: Option<Instant>,
    prev: Option<(u64, u64, Instant)>,
}

impl NetCounter {
    fn new() -> Self {
        Self {
            indexes: Vec::new(),
            last_scan: None,
            prev: None,
        }
    }

    fn rescan(&mut self) {
        self.indexes.clear();
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        unsafe {
            if GetIfTable2(&mut table).is_err() || table.is_null() {
                return;
            }
            let t = &*table;
            let rows = std::slice::from_raw_parts(t.Table.as_ptr(), t.NumEntries as usize);
            for r in rows {
                if is_physical_up(r) {
                    self.indexes.push(r.InterfaceIndex);
                }
            }
            FreeMibTable(table as *const _);
        }
    }

    fn sample(&mut self) -> (f32, f32) {
        // Nuova scansione ogni 30 s (cavo staccato, Wi-Fi che cambia scheda)
        if self.last_scan.is_none_or(|t| t.elapsed().as_secs() >= 30) {
            self.last_scan = Some(Instant::now());
            self.rescan();
            self.prev = None;
        }
        let (mut rx, mut tx) = (0u64, 0u64);
        for &idx in &self.indexes {
            let mut row = MIB_IF_ROW2 {
                InterfaceIndex: idx,
                ..Default::default()
            };
            if unsafe { GetIfEntry2(&mut row) }.is_ok() {
                rx = rx.wrapping_add(row.InOctets);
                tx = tx.wrapping_add(row.OutOctets);
            }
        }
        let now = Instant::now();
        let out = match self.prev {
            Some((prx, ptx, at)) => {
                let dt = now.duration_since(at).as_secs_f32().max(0.05);
                (
                    rx.saturating_sub(prx) as f32 / 1024.0 / dt,
                    tx.saturating_sub(ptx) as f32 / 1024.0 / dt,
                )
            }
            None => (0.0, 0.0),
        };
        self.prev = Some((rx, tx, now));
        out
    }
}

fn is_physical_up(r: &MIB_IF_ROW2) -> bool {
    let flags = r.InterfaceAndOperStatusFlags._bitfield;
    let hardware = flags & 0x01 != 0;
    let filter = flags & 0x02 != 0;
    hardware
        && !filter
        && r.OperStatus == IfOperStatusUp
        && r.Type != IF_TYPE_SOFTWARE_LOOPBACK
        && r.Type != IF_TYPE_TUNNEL
}

/// Numero di processi in esecuzione (come "Processi" in AIDA64).
pub fn process_count() -> Option<u32> {
    let mut pids = vec![0u32; 2048];
    loop {
        let mut needed = 0u32;
        let bytes = (pids.len() * 4) as u32;
        unsafe { EnumProcesses(pids.as_mut_ptr(), bytes, &mut needed) }.ok()?;
        if needed < bytes || pids.len() >= 65536 {
            return Some(needed / 4);
        }
        pids.resize(pids.len() * 2, 0);
    }
}
